use std::process::ExitCode;

use anyhow::Result;
use clap::{Args, Subcommand};

use foundry_ui::UI;
use sncast::helpers::configuration::CastConfig;

#[derive(Args, Debug)]
pub struct Devnet {
    #[command(subcommand)]
    command: DevnetCommands,
}

#[derive(Debug, Subcommand)]
enum DevnetCommands {}

pub async fn devnet(args: Devnet, config: CastConfig, ui: &UI) -> Result<ExitCode> {
    Ok(ExitCode::SUCCESS)
}
