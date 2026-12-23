use std::process::ExitCode;

use anyhow::Result;
use clap::{Args, Subcommand};

use foundry_ui::UI;
use sncast::{
    get_account,
    helpers::{configuration::CastConfig, devnet::provider::DevnetProvider, rpc::RpcArgs},
};
use starknet_rust::accounts::Account;
use starknet_rust_crypto::Felt;

mod get;
mod mint;

#[derive(Debug, Args)]
pub struct Balance {
    #[command(subcommand)]
    command: BalanceCommands,
}

#[derive(Debug, Subcommand)]
enum BalanceCommands {
    Get(get::Get),
    Mint(mint::Mint),
}

pub async fn balance(
    args: Balance,
    provider: DevnetProvider,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    match args.command {
        BalanceCommands::Get(args) => get::get(args, provider, config, ui).await,
        BalanceCommands::Mint(args) => mint::mint(args, provider, config, ui).await,
    }
}

async fn get_account_address(
    provider: DevnetProvider,
    config: &CastConfig,
    ui: &UI,
) -> Result<Felt> {
    let rpc_args = RpcArgs {
        url: Some(provider.url.clone()),
        network: None,
    };

    get_account(config, &provider.into(), &rpc_args, ui)
        .await
        .map(|a| a.address())
}
