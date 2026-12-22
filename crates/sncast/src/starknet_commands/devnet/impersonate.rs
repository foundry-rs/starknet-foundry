use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use foundry_ui::UI;
use sncast::helpers::{configuration::CastConfig, devnet::provider::DevnetProvider};
use starknet_rust_crypto::Felt;

use crate::starknet_commands::utils::felt_or_id::FeltOrId;

#[derive(Args, Debug)]
pub struct Impersonate {
    /// Account address to impersonate (auto, hex, decimal, or @alias from snfoundry.toml).
    /// Pass auto to impersonate every account that does not exist in the devnet's state.
    /// Prepend - to disable impersonation.
    #[arg(allow_hyphen_values = true)]
    account_address: String,
}

#[derive(Debug)]
enum AccountSelector {
    Auto,
    Address(Felt),
}

fn parse_account_address(
    account_address: &str,
    config: &CastConfig,
) -> Result<(bool, AccountSelector)> {
    let (enable, address) = match account_address.strip_prefix('-') {
        Some(address) => (false, address),
        None => (true, account_address),
    };

    let address = match address {
        "auto" => AccountSelector::Auto,
        _ => FeltOrId::new(address.to_string())
            .resolve_alias_or_felt(config)
            .map(AccountSelector::Address)?,
    };

    Ok((enable, address))
}

pub async fn impersonate(
    args: Impersonate,
    provider: DevnetProvider,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    let (enable, address) = parse_account_address(&args.account_address, &config)?;
    dbg!(enable, address);

    Ok(ExitCode::SUCCESS)
}
