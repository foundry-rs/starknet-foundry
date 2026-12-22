use std::process::ExitCode;

use anyhow::Result;
use clap::{Args, Subcommand};

use foundry_ui::UI;
use sncast::helpers::{
    configuration::CastConfig,
    devnet::{self, provider::DevnetProvider},
};
use url::Url;

mod balance;
mod impersonate;

#[derive(Args, Debug)]
pub struct Devnet {
    /// Devnet's instance URL. Omit to auto-detect;
    #[arg(short, long)]
    url: Option<Url>,
    #[command(subcommand)]
    command: DevnetCommands,
}

#[derive(Debug, Subcommand)]
enum DevnetCommands {
    /// Get or mint tokens.
    Balance(balance::Balance),
    /// Impersonate an account
    Impersonate(impersonate::Impersonate),
}

pub async fn devnet(args: Devnet, config: CastConfig, ui: &UI) -> Result<ExitCode> {
    let provider = if let Some(url) = args.url {
        let provider = DevnetProvider::new(url.as_str());
        provider.ensure_alive().await?;
        provider
    } else {
        let url = devnet::detection::detect_devnet_url().await?;
        DevnetProvider::new(url.as_str())
    };

    match args.command {
        DevnetCommands::Balance(args) => balance::balance(args, provider, config, ui).await,
        DevnetCommands::Impersonate(args) => {
            impersonate::impersonate(args, provider, config, ui).await
        }
    }
}
