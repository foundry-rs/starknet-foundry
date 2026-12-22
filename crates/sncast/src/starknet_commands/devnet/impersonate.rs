use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use foundry_ui::UI;
use sncast::{
    helpers::{
        command::process_command_result, configuration::CastConfig,
        devnet::provider::DevnetProvider,
    },
    response::devnet::impersonate::ImpersonateResponse,
};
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

fn parse_account_address(
    account_address: &str,
    config: &CastConfig,
) -> Result<(bool, Option<Felt>)> {
    let (enable, address) = match account_address.strip_prefix('-') {
        Some(address) => (false, address),
        None => (true, account_address),
    };

    let address = match address {
        "auto" => None,
        _ => Some(FeltOrId::new(address.to_string()).resolve_alias_or_felt(config)?),
    };

    Ok((enable, address))
}

pub async fn impersonate(
    args: Impersonate,
    provider: DevnetProvider,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    let (enabled, account_address) = parse_account_address(&args.account_address, &config)?;

    let result = match (enabled, account_address) {
        (true, None) => provider.auto_impersonate().await,
        (false, None) => provider.stop_auto_impersonate().await,
        (true, Some(address)) => provider.impersonate_account(address).await,
        (false, Some(address)) => provider.stop_impersonate_account(address).await,
    }
    .map(|()| ImpersonateResponse {
        enabled,
        account_address,
    });

    Ok(process_command_result(
        "devnet impersonate",
        result,
        ui,
        None,
    ))
}
