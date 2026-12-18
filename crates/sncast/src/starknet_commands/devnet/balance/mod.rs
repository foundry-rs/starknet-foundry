use std::process::ExitCode;

use anyhow::Result;
use clap::{Args, Subcommand};

use foundry_ui::UI;
use sncast::helpers::{configuration::CastConfig, devnet::provider::DevnetProvider};

mod get;

#[derive(Debug, Args)]
pub struct Balance {
    #[command(subcommand)]
    command: BalanceCommands,
}

#[derive(Debug, Subcommand)]
enum BalanceCommands {
    Get(get::Get),
}

pub async fn balance(
    args: Balance,
    provider: DevnetProvider,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    match args.command {
        BalanceCommands::Get(args) => get::get(args, provider, config, ui).await,
    }
}
