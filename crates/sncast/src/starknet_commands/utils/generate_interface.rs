use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    io::ErrorKind,
    path::Path,
    process::ExitCode,
    sync::LazyLock,
};

use anyhow::{Context, Result, bail, ensure};
use camino::Utf8PathBuf;
use clap::Args;
use foundry_ui::UI;
use regex::Regex;
use sncast::{
    get_block_id,
    helpers::{
        command::process_command_result, configuration::CastConfig,
        generate_interface::render_interface, rpc::RpcArgs,
    },
    response::utils::generate_interface::GenerateInterfaceResponse,
};
use starknet_rust::core::types::{
    ContractClass,
    contract::{AbiEntry, AbiFunction, AbiNamedMember, StateMutability},
};
use tempfile::NamedTempFile;

use crate::starknet_commands::get::class::ClassIdentifier;

const TRAIT_NAME: &str = "IContract";

#[derive(Args, Debug)]
pub struct GenerateInterface {
    #[command(flatten)]
    rpc: RpcArgs,

    /// Block identifier from which class should be fetched
    /// Possible values: `pre_confirmed`, `latest`, block hash (0x prefixed string)
    /// and block number (u64)
    #[arg(short, long, default_value = "pre_confirmed")]
    pub block_id: String,

    #[command(flatten)]
    identifier: ClassIdentifier,

    /// Replace an existing output file
    #[arg(long)]
    force: bool,

    /// Path to the generated .cairo file
    output: Utf8PathBuf,
}

pub async fn generate_interface(
    args: GenerateInterface,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    ensure!(
        args.output.extension() == Some("cairo"),
        "Output path must end in .cairo"
    );
    let block_id = get_block_id(&args.block_id)?;
    let provider = args.rpc.get_provider(&config, ui).await?;
    let class = args
        .identifier
        .get_class(block_id, &provider, &config)
        .await?
        .response;

    let ContractClass::Sierra(class) = class else {
        bail!("Interface generation is only supported for Sierra (Cairo 1) contract classes");
    };

    let abi = serde_json::from_str::<Vec<AbiEntry>>(&class.abi)
        .context("Failed to deserialize the contract class ABI")?;

    let mut file = NamedTempFile::new()?;
    render_interface(&mut file, &abi)?;
    save_file(file, &args.output, args.force)?;

    Ok(process_command_result(
        "utils generate-interface",
        Ok(GenerateInterfaceResponse { path: args.output }),
        ui,
        None,
    ))
}

fn save_file(file: NamedTempFile, path: impl AsRef<Path>, force: bool) -> Result<()> {
    if force {
        file.persist(path)?;
        return Ok(());
    }

    if let Err(e) = file.persist_noclobber(path) {
        match e.error.kind() {
            ErrorKind::AlreadyExists => {
                bail!("The output file already exists. Use --force to replace it")
            }
            _ => return Err(e.into()),
        }
    }

    Ok(())
}

fn abi_functions(abi: &[AbiEntry]) -> impl Iterator<Item = &AbiFunction> {
    abi.iter().flat_map(|entry| {
        let items = if let AbiEntry::Interface(interface) = entry {
            interface.items.as_slice()
        } else {
            std::slice::from_ref(entry)
        };
        items.iter().filter_map(|item| match item {
            AbiEntry::Function(function) => Some(function),
            _ => None,
        })
    })
}

fn _render_interface(abi: &[AbiEntry]) -> Result<String> {
    let mut types = Types::new(abi)?;
    let mut interface = format!("#[starknet::interface]\npub trait {TRAIT_NAME}<TState> {{\n");
    let mut functions = abi_functions(abi).peekable();
    ensure!(
        functions.peek().is_some(),
        "The ABI has no callable functions"
    );
    for function in functions {
        let name = identifier(&function.name)?;
        let receiver = match function.state_mutability {
            StateMutability::External => "ref self: TState",
            StateMutability::View => "self: @TState",
        };
        write!(interface, "    fn {name}({receiver}")?;
        for input in &function.inputs {
            let name = identifier(&input.name)?;
            let ty = types.render(&input.r#type)?;
            write!(interface, ", {name}: {ty}")?;
        }
        interface.push(')');
        let outputs = function
            .outputs
            .iter()
            .map(|output| types.render(&output.r#type))
            .collect::<Result<Vec<_>>>()?;
        match outputs.as_slice() {
            [] => {}
            [output] => write!(interface, " -> {output}")?,
            _ => write!(interface, " -> ({})", outputs.join(", "))?,
        }
        interface.push_str(";\n");
    }
    interface.push_str("}\n");

    let mut source = types.render_definitions()?;
    source.push_str(&interface);
    Ok(source)
}

struct TypeDefinition<'a> {
    name: String,
    kind: &'static str,
    fields: &'a [AbiNamedMember],
}

struct Types<'a> {
    definitions: HashMap<&'a str, TypeDefinition<'a>>,
    used: HashSet<&'a str>,
    pending: Vec<&'a str>,
}

impl<'a> Types<'a> {
    fn new(abi: &'a [AbiEntry]) -> Result<Self> {
        let mut definitions = HashMap::new();
        let mut names = HashSet::from([
            "core".to_owned(),
            "starknet".to_owned(),
            "TState".to_owned(),
        ]);
        for entry in abi {
            let (path, kind, fields) = match entry {
                AbiEntry::Struct(entry) => (&entry.name, "struct", entry.members.as_slice()),
                AbiEntry::Enum(entry) => (&entry.name, "enum", entry.variants.as_slice()),
                _ => continue,
            };
            if path.starts_with("core::") {
                continue;
            }
            let base = path
                .split("::<")
                .next()
                .expect("split always yields one item");
            let base = identifier(
                base.rsplit("::")
                    .next()
                    .expect("split always yields one item"),
            )?;
            let base = if base.starts_with(TRAIT_NAME) {
                format!("Abi{base}")
            } else {
                base.to_owned()
            };
            let mut name = base.clone();
            for suffix in 2.. {
                if names.insert(name.clone()) {
                    break;
                }
                name = format!("{base}{suffix}");
            }
            definitions.insert(path.as_str(), TypeDefinition { name, kind, fields });
        }
        Ok(Self {
            definitions,
            used: HashSet::new(),
            pending: vec![],
        })
    }

    fn render(&mut self, ty: &str) -> Result<String> {
        static PATH: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?-u:\b[A-Za-z_]\w*(?:::[A-Za-z_]\w*)*)").unwrap());
        ensure!(
            ty.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_:@<>,()[];- \t".contains(&byte)),
            "Invalid Cairo type in the ABI: {ty}"
        );

        let mut rendered = String::new();
        let mut offset = 0;
        while let Some(path) = PATH.find_at(ty, offset) {
            rendered.push_str(&ty[offset..path.start()]);
            offset = path.end();
            let path_text = path.as_str();
            if let Some(path) = path_text.strip_prefix("core::starknet::") {
                write!(rendered, "starknet::{path}")?;
                continue;
            }
            if path_text.starts_with("core::") {
                rendered.push_str(path_text);
                continue;
            }

            // A custom generic appears in the ABI as a concrete type. Its generated
            // declaration already contains the specialized fields.
            let end = if let Some(arguments) = ty[offset..].strip_prefix("::<") {
                let mut depth = 1;
                let close = arguments.bytes().position(|byte| {
                    match byte {
                        b'<' => depth += 1,
                        b'>' => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                });
                offset + 3 + close.context("Unclosed generic type in the ABI")? + 1
            } else {
                offset
            };
            let full_path = &ty[path.start()..end];
            if let Some((&key, definition)) = self.definitions.get_key_value(full_path) {
                rendered.push_str(&definition.name);
                if self.used.insert(key) {
                    self.pending.push(key);
                }
                offset = end;
            } else {
                ensure!(
                    !path_text.contains("::"),
                    "The ABI does not define Cairo type {full_path}"
                );
                rendered.push_str(path_text);
            }
        }
        rendered.push_str(&ty[offset..]);
        Ok(rendered)
    }

    fn render_definitions(mut self) -> Result<String> {
        let mut source = String::new();
        let mut index = 0;
        while let Some(&path) = self.pending.get(index) {
            let TypeDefinition { name, kind, fields } = &self.definitions[path];
            let visibility = if *kind == "struct" { "pub " } else { "" };
            writeln!(source, "#[derive(Drop, Serde)]\npub {kind} {name} {{")?;
            for field in *fields {
                let name = identifier(&field.name)?;
                let ty = self.render(&field.r#type)?;
                writeln!(source, "    {visibility}{name}: {ty},")?;
            }
            source.push_str("}\n\n");
            index += 1;
        }
        Ok(source)
    }
}

fn identifier(name: &str) -> Result<&str> {
    static IDENTIFIER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?-u:\A[A-Za-z_]\w*\z)").unwrap());
    ensure!(
        IDENTIFIER.is_match(name),
        "Invalid Cairo identifier in the ABI: {name}"
    );
    Ok(name)
}
