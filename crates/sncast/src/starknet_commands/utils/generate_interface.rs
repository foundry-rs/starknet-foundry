use std::{io::ErrorKind, path::Path, process::ExitCode};

use anyhow::{Context, Result, bail, ensure};
use camino::Utf8PathBuf;
use clap::Args;
use foundry_ui::UI;
use sncast::{
    get_block_id,
    helpers::{
        command::process_command_result, configuration::CastConfig,
        generate_interface::render_interface, rpc::RpcArgs,
    },
    response::utils::generate_interface::GenerateInterfaceResponse,
};
use starknet_rust::core::types::{ContractClass, contract::AbiEntry};
use tempfile::NamedTempFile;

use crate::starknet_commands::get::class::ClassIdentifier;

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
