



use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    io::Write,
    sync::LazyLock,
};

use anyhow::{Context, Result};
use indoc::formatdoc;
use itertools::Itertools;
use regex::Regex;
use starknet_rust::core::types::contract::{
    AbiEntry, AbiEnum, AbiEvent, AbiInterface, AbiStruct, StateMutability, TypedAbiEvent,
};

const INDENT_SIZE: usize = 4;

macro_rules! indented {
    (writedoc, $writer:expr, $indent:expr, $($args:tt)+) => {{
        let indent = $indent;
        let document = formatdoc!($($args)+);
        let writer = &mut *($writer);
        document
            .split_inclusive('\n')
            .try_for_each(|line| indented!(write, writer, indent, "{line}"))
    }};
    ($write:ident, $writer:expr, $indent:expr $(,)?) => {
        $write!($writer, "{:width$}", "", width = $indent)
    };
    ($write:ident, $writer:expr, $indent:expr, $($args:tt)+) => {
        $write!(
            $writer,
            "{:width$}{}",
            "",
            format_args!($($args)+),
            width = $indent
        )
    };
}

#[derive(Debug)]
enum Declaration<'a> {
    Struct(&'a AbiStruct),
    Enum(&'a AbiEnum),
    Interface(&'a AbiInterface),
    Module(Module<'a>),
}

impl<'a> Declaration<'a> {
    fn from_abi_entry(abi_entry: &'a AbiEntry) -> Option<Self> {
        match abi_entry {
            AbiEntry::Struct(abi_struct) => Some(Self::Struct(abi_struct)),
            AbiEntry::Enum(abi_enum) => Some(Self::Enum(abi_enum)),
            AbiEntry::Interface(abi_interface) => Some(Self::Interface(abi_interface)),
            _ => None,
        }
    }

    fn name(&self) -> &'a str {
        match self {
            Declaration::Struct(abi_struct) => &abi_struct.name,
            Declaration::Enum(abi_enum) => &abi_enum.name,
            Declaration::Interface(abi_interface) => &abi_interface.name,
            Declaration::Module(module) => module.package_name,
        }
    }

    fn render(&self, writer: &mut impl Write, project_name: &str, indent: usize) -> Result<()> {
        match self {
            Self::Struct(abi_struct) => render_struct(writer, abi_struct, project_name, indent),
            Self::Enum(abi_enum) => render_enum(writer, abi_enum, project_name, indent),
            Self::Interface(abi_interface) => {
                render_abi_interface(writer, abi_interface, project_name, indent)
            }
            Self::Module(module) => module.render(writer, indent),
        }
    }
}

fn render_struct(
    writer: &mut impl Write,
    abi_struct: &AbiStruct,
    project_name: &str,
    indent: usize,
) -> Result<()> {
    let (name, parameters) = generic_definition(&abi_struct.name, project_name);
    indented!(
        writedoc,
        writer,
        indent,
        "
            #[derive(Drop, Serde)]
            pub struct {name} {{
        "
    )
    .context("failed to write struct header")?;

    for member in &abi_struct.members {
        indented!(
            writeln,
            writer,
            indent + INDENT_SIZE,
            "pub {}: {},",
            member.name,
            render_type(&member.r#type, project_name, parameters.as_ref())
        )
        .with_context(|| format!("failed to write struct member {}", member.name))?;
    }

    indented!(writeln, writer, indent, "}}").context("failed to write struct footer")
}

fn render_enum(
    writer: &mut impl Write,
    abi_enum: &AbiEnum,
    project_name: &str,
    indent: usize,
) -> Result<()> {
    let (name, parameters) = generic_definition(&abi_enum.name, project_name);
    indented!(
        writedoc,
        writer,
        indent,
        "
            #[derive(Drop, Serde)]
            pub enum {name} {{
        "
    )
    .context("failed to write enum header")?;

    for variant in &abi_enum.variants {
        let variant_type = render_type(&variant.r#type, project_name, parameters.as_ref());
        let result = match variant_type.as_ref() {
            "()" => indented!(writeln, writer, indent + INDENT_SIZE, "{},", variant.name),
            variant_type => indented!(
                writeln,
                writer,
                indent + INDENT_SIZE,
                "{}: {variant_type},",
                variant.name
            ),
        };

        result.with_context(|| format!("failed to write enum variant {}", variant.name))?;
    }

    indented!(writeln, writer, indent, "}}").context("failed to enum struct footer")
}

fn render_abi_interface(
    writer: &mut impl Write,
    abi_interface: &AbiInterface,
    project_name: &str,
    indent: usize,
) -> Result<()> {
    indented!(
        writedoc,
        writer,
        indent,
        "
            #[starknet::interface]
            pub trait {}<T> {{
        ",
        strip_identifier(&abi_interface.name, project_name)
    )
    .context("failed to write interface header")?;

    let methods = abi_interface.items.iter().filter_map(|entry| match entry {
        AbiEntry::Function(abi_function) => Some(abi_function),
        _ => None,
    });

    for method in methods {
        indented!(write, writer, indent + INDENT_SIZE, "fn {}(", method.name).with_context(
            || {
                format!(
                    "failed to write interface method {} declaration",
                    method.name
                )
            },
        )?;

        match method.state_mutability {
            StateMutability::External => write!(writer, "ref self: T"),
            StateMutability::View => write!(writer, "self: @T"),
        }
        .with_context(|| format!("failed to write interface method {} state", method.name))?;

        for arg in &method.inputs {
            write!(
                writer,
                ", {}: {}",
                arg.name,
                strip_identifier(&arg.r#type, project_name)
            )
            .with_context(|| {
                format!(
                    "failed to write interface method {} arg {}",
                    method.name, arg.name
                )
            })?;
        }

        if let Some(output) = method.outputs.first() {
            writeln!(
                writer,
                ") -> {};",
                strip_identifier(&output.r#type, project_name)
            )
        } else {
            writeln!(writer, ");")
        }
        .with_context(|| format!("failed to write interface method {} output", method.name))?;
    }

    indented!(writeln, writer, indent, "}}").context("failed to write interface footer")
}

#[derive(Debug)]
struct Module<'a> {
    package_name: &'a str,
    children: Vec<Declaration<'a>>,
}

impl<'a> Module<'a> {
    fn new(abi: &'a [AbiEntry], package_name: &'a str) -> Self {
        let mut children = Vec::new();
        let mut submodule_paths = Vec::new();

        let mut seen_declarations = HashSet::new();

        let declarations = abi
            .iter()
            .filter_map(Declaration::from_abi_entry)
            .filter(|decl| {
                seen_declarations.insert(generic_definition(decl.name(), package_name).0)
            });

        for child in declarations {
            let name = child.name();
            let Some(rest) = name.strip_prefix(package_name) else {
                continue;
            };

            if let Some((module_name, suffix)) = rest.split_once("::")
                && !suffix.starts_with('<')
            {
                let prefix_len = package_name.len() + module_name.len() + "::".len();
                submodule_paths.push(&name[..prefix_len]);
            } else {
                children.push(child);
            }
        }

        let mut seen_submodules = HashSet::new();

        children.extend(
            submodule_paths
                .into_iter()
                .filter(|&p| seen_submodules.insert(p))
                .map(|path| Declaration::Module(Self::new(abi, path))),
        );

        Self {
            package_name,
            children,
        }
    }

    fn render(&self, writer: &mut impl Write, indent: usize) -> Result<()> {
        let module_name = self
            .package_name
            .strip_suffix("::")
            .and_then(|path| path.rsplit_once("::"))
            .map(|(_, name)| name);

        let child_indent = if module_name.is_some() {
            indent + INDENT_SIZE
        } else {
            0
        };

        if let Some(name) = module_name {
            indented!(writeln, writer, indent, "pub mod {name} {{")
                .context("failed to write module header")?;
        }

        for (index, child) in self.children.iter().enumerate() {
            if index > 0 {
                writeln!(writer).context("failed to write blank line between declarations")?;
            }
            child.render(writer, self.package_name, child_indent)?;
        }

        if module_name.is_some() {
            indented!(writeln, writer, indent, "}}").context("failed to write module footer")?;
        }

        Ok(())
    }
}

pub fn render_interface(writer: &mut impl Write, abi: &[AbiEntry]) -> Result<()> {
    let project_name = get_project_name(abi).context("cannot infer project name")?;
    Module::new(abi, project_name).render(writer, 0)
}

fn get_project_name(abi: &[AbiEntry]) -> Option<&str> {
    let event_name = abi.iter().rev().find_map(|entry| match entry {
        AbiEntry::Event(AbiEvent::Typed(TypedAbiEvent::Enum(event)))
            if event.name.ends_with("::Event") =>
        {
            Some(event.name.as_str())
        }
        _ => None,
    })?;

    let (name, _) = event_name.split_once("::")?;
    (!name.is_empty()).then_some(&event_name[..name.len() + 2])
}

static GENERIC_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+?)::<(.*)>$").expect("regex should compile"));

fn generic_definition<'a>(
    name: &'a str,
    project_name: &str,
) -> (Cow<'a, str>, Option<HashMap<&'a str, String>>) {
    let Some(captures) = GENERIC_REGEX.captures(name) else {
        return (strip_identifier(name, project_name), None);
    };

    let (_, [name, arguments]) = captures.extract();
    let mut parameters = HashMap::new();

    let parameter_names = comma_separated(arguments)
        .enumerate()
        .map(|(index, argument)| {
            let parameter = ('T'..='Z')
                .nth(index)
                .map_or_else(|| format!("T{index}"), |letter| letter.to_string());
            // The ABI only records concrete types. Use the first parameter when arguments coincide.
            parameters
                .entry(argument.trim())
                .or_insert_with(|| parameter.clone());
            parameter
        })
        .join(", ");

    let name = strip_identifier(name, project_name);

    (
        Cow::Owned(format!("{name}<{parameter_names}>")),
        Some(parameters),
    )
}

fn comma_separated(identifier: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0usize;

    identifier.split(move |character| {
        match character {
            '(' | '<' => depth += 1,
            ')' | '>' => depth = depth.saturating_sub(1),
            ',' => return depth == 0,
            _ => {}
        }

        false
    })
}

fn strip_identifier<'a>(identifier: &'a str, project_name: &str) -> Cow<'a, str> {
    render_type(identifier, project_name, None)
}

fn render_type<'a>(
    identifier: &'a str,
    project_name: &str,
    parameters: Option<&'a HashMap<&str, String>>,
) -> Cow<'a, str> {
    if let Some(parameter) = parameters.and_then(|parameters| parameters.get(identifier)) {
        return Cow::Borrowed(parameter);
    }

    // Tuples
    if let Some(tuple) = identifier.strip_circumfix('(', ')') {
        let elements = comma_separated(tuple)
            .map(|e| render_type(e.trim(), project_name, parameters))
            .join(", ");

        return Cow::Owned(format!("({elements})"));
    }

    // Generics
    if let Some(captures) = GENERIC_REGEX.captures(identifier) {
        let wrapper = strip_identifier(&captures[1], project_name);
        let generic = comma_separated(&captures[2])
            .map(|g| render_type(g.trim(), project_name, parameters))
            .join(", ");

        return Cow::Owned(format!("{wrapper}<{generic}>"));
    }

    // User defined types
    if let Some(identifier) = identifier.strip_prefix(project_name) {
        return Cow::Borrowed(identifier);
    }

    // Core types
    let Some(identifier_parts) = identifier.rsplit_once("::") else {
        return Cow::Borrowed(identifier);
    };

    let identifier = match identifier_parts {
        // Types in the Cairo 2024_07 prelude.
        ("core", name @ ("bool" | "felt252" | "usize"))
        | ("core::array", name @ ("Array" | "Span"))
        | ("core::box", name @ "Box")
        | ("core::byte_array", name @ "ByteArray")
        | ("core::bytes_31", name @ "bytes31")
        | (
            "core::integer",
            name @ ("i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128"
            | "u256"),
        )
        | ("core::nullable", name @ "Nullable")
        | ("core::option", name @ "Option")
        | ("core::panics", name @ ("Panic" | "PanicResult"))
        | ("core::result", name @ "Result")
        | ("core::starknet", name @ "System")
        | ("core::zeroable", name @ "NonZero") => name,
        // Public re-exports from the Starknet module.
        ("core::starknet::contract_address", "ContractAddress") => "starknet::ContractAddress",
        ("core::starknet::class_hash", "ClassHash") => "starknet::ClassHash",
        ("core::starknet::eth_address", "EthAddress") => "starknet::EthAddress",
        ("core::starknet::storage_access", "StorageAddress") => "starknet::StorageAddress",
        ("core::starknet::info", "BlockInfo") => "starknet::BlockInfo",
        ("core::starknet::info::v3", "ExecutionInfo") => "starknet::ExecutionInfo",
        ("core::starknet::info::v3", "TxInfo") => "starknet::TxInfo",
        ("core::starknet::info::v2", "ResourceBounds") => "starknet::ResourcesBounds",
        _ => identifier,
    };

    Cow::Borrowed(identifier)
}

#[cfg(test)]
mod tests {
    use core::panic;

    use super::*;
    use indoc::{indoc, printdoc};
    use test_case::test_case;

    #[track_caller]
    fn assert_output(real: &str, expected: &str) {
        if real.trim() == expected.trim() {
            return;
        }

        printdoc! {"
            Mismatched output

            Expected:
            ===
            {}
            ===

            Got:
            ===
            {}
            ===
        ", expected.trim(), real.trim()};

        panic!();
    }

    #[test]
    fn generates_interface() {
        let abi_src = r#"[{"type":"impl","name":"PointImpl","interface_name":"generate_interface::IPoint"},{"type":"struct","name":"generate_interface::Point","members":[{"name":"x","type":"core::integer::u32"},{"name":"y","type":"core::integer::u32"}]},{"type":"interface","name":"generate_interface::IPoint","items":[{"type":"function","name":"origin","inputs":[],"outputs":[{"type":"generate_interface::Point"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::PointContract::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
                #[derive(Drop, Serde)]
                pub struct Point {
                    pub x: u32,
                    pub y: u32,
                }

                #[starknet::interface]
                pub trait IPoint<T> {
                    fn origin(self: @T) -> Point;
                }
            "},
        );
    }

    #[test]
    fn handles_submodules() {
        let abi_src = r#"[{"type":"impl","name":"PointImpl","interface_name":"generate_interface::IPoint"},{"type":"struct","name":"generate_interface::geometry::Point","members":[{"name":"x","type":"core::integer::u32"},{"name":"y","type":"core::integer::u32"}]},{"type":"enum","name":"generate_interface::lookup::PointLookup","variants":[{"name":"Found","type":"generate_interface::geometry::Point"},{"name":"Missing","type":"()"}]},{"type":"interface","name":"generate_interface::IPoint","items":[{"type":"function","name":"origin","inputs":[],"outputs":[{"type":"generate_interface::geometry::Point"}],"state_mutability":"view"},{"type":"function","name":"lookup","inputs":[{"name":"point","type":"generate_interface::geometry::Point"}],"outputs":[{"type":"generate_interface::lookup::PointLookup"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::PointContract::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[starknet::interface]
            pub trait IPoint<T> {
                fn origin(self: @T) -> geometry::Point;
                fn lookup(self: @T, point: geometry::Point) -> lookup::PointLookup;
            }

            pub mod geometry {
                #[derive(Drop, Serde)]
                pub struct Point {
                    pub x: u32,
                    pub y: u32,
                }
            }

            pub mod lookup {
                #[derive(Drop, Serde)]
                pub enum PointLookup {
                    Found: generate_interface::geometry::Point,
                    Missing,
                }
            }
            "},
        );
    }

    #[test]
    fn handles_external_dependencies() {
        let abi_src = r#"[{"type":"impl","name":"PointImpl","interface_name":"generate_interface::IPoint"},{"type":"struct","name":"openzeppelin_interfaces::token::erc20::IERC20Dispatcher","members":[{"name":"contract_address","type":"core::starknet::contract_address::ContractAddress"}]},{"type":"struct","name":"core::integer::u256","members":[{"name":"low","type":"core::integer::u128"},{"name":"high","type":"core::integer::u128"}]},{"type":"interface","name":"generate_interface::IPoint","items":[{"type":"function","name":"token_balance","inputs":[{"name":"token","type":"openzeppelin_interfaces::token::erc20::IERC20Dispatcher"},{"name":"account","type":"core::starknet::contract_address::ContractAddress"}],"outputs":[{"type":"core::integer::u256"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::PointContract::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[starknet::interface]
            pub trait IPoint<T> {
                fn token_balance(self: @T, token: openzeppelin_interfaces::token::erc20::IERC20Dispatcher, account: starknet::ContractAddress) -> u256;
            }
            "},
        );
    }

    #[test]
    fn handles_generics() {
        let abi_src = r#"[{"type":"impl","name":"TokenQueriesImpl","interface_name":"generate_interface::ITokenQueries"},{"type":"struct","name":"core::integer::u256","members":[{"name":"low","type":"core::integer::u128"},{"name":"high","type":"core::integer::u128"}]},{"type":"enum","name":"generate_interface::TokenQueryResult::<core::integer::u256>","variants":[{"name":"Value","type":"core::integer::u256"},{"name":"MissingToken","type":"()"}]},{"type":"struct","name":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u256>","members":[{"name":"token","type":"core::starknet::contract_address::ContractAddress"},{"name":"result","type":"generate_interface::TokenQueryResult::<core::integer::u256>"}]},{"type":"enum","name":"generate_interface::TokenQueryResult::<core::integer::u8>","variants":[{"name":"Value","type":"core::integer::u8"},{"name":"MissingToken","type":"()"}]},{"type":"struct","name":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u8>","members":[{"name":"token","type":"core::starknet::contract_address::ContractAddress"},{"name":"result","type":"generate_interface::TokenQueryResult::<core::integer::u8>"}]},{"type":"interface","name":"generate_interface::ITokenQueries","items":[{"type":"function","name":"query_balance","inputs":[],"outputs":[{"type":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u256>"}],"state_mutability":"view"},{"type":"function","name":"query_decimals","inputs":[],"outputs":[{"type":"generate_interface::TokenQueryResponse::<core::starknet::contract_address::ContractAddress, core::integer::u8>"}],"state_mutability":"view"}]},{"type":"event","name":"generate_interface::TokenQueries::Event","kind":"enum","variants":[]}]"#;
        let abi: Vec<AbiEntry> = serde_json::from_str(abi_src).unwrap();

        let mut result = Vec::new();

        render_interface(&mut result, &abi).unwrap();

        assert_output(
            &String::from_utf8(result).unwrap(),
            indoc! {"
            #[derive(Drop, Serde)]
            pub enum TokenQueryResult<T> {
                Value: T,
                MissingToken,
            }

            #[derive(Drop, Serde)]
            pub struct TokenQueryResponse<T, U> {
                pub token: T,
                pub result: TokenQueryResult<U>,
            }

            #[starknet::interface]
            pub trait ITokenQueries<T> {
                fn query_balance(self: @T) -> TokenQueryResponse<starknet::ContractAddress, u256>;
                fn query_decimals(self: @T) -> TokenQueryResponse<starknet::ContractAddress, u8>;
            }
            "},
        );
    }

    #[test_case("foo::Bar", "Bar")]
    #[test_case("core::array::Array::<foo::Bar>", "Array<Bar>")]
    #[test_case("core::option::Option::<foo::Bar>", "Option<Bar>")]
    #[test_case(
        "core::array::Array::<core::option::Option::<foo::Bar>>",
        "Array<Option<Bar>>"
    )]
    #[test_case(
        "core::array::Array::<core::starknet::eth_address::EthAddress>",
        "Array<starknet::EthAddress>"
    )]
    #[test_case("core::starknet::System", "System")]
    #[test_case(
        "core::dict::Felt252Dict::<core::felt252>",
        "core::dict::Felt252Dict<felt252>"
    )]
    #[test_case(
        "core::result::Result::<foo::Bar, core::felt252>",
        "Result<Bar, felt252>"
    )]
    #[test_case(
        "core::result::Result::<core::result::Result::<foo::Bar, core::felt252>, core::felt252>",
        "Result<Result<Bar, felt252>, felt252>"
    )]
    #[test_case("(foo::Bar, core::felt252)", "(Bar, felt252)")]
    #[test_case("(foo::Bar, (foo::Baz, core::felt252))", "(Bar, (Baz, felt252))")]
    fn strip_identifier_test(identifier: &str, expected: &str) {
        assert_eq!(strip_identifier(identifier, "foo::"), expected);
    }
}
