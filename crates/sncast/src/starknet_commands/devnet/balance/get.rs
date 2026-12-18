use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use foundry_ui::UI;
use sncast::{
    get_account, get_block_id,
    helpers::{
        command::process_command_result, configuration::CastConfig,
        devnet::provider::DevnetProvider, rpc::RpcArgs, token::Token,
    },
    response::devnet::balance::get::GetResponse,
};
use starknet_rust::{accounts::Account, core::types::Felt};

#[derive(Args, Debug)]
pub struct Get {
    /// Block identifier on which account balance should be fetched.
    /// Possible values: `pre_confirmed`, `latest`, block hash (0x prefixed string)
    /// and block number (u64)
    #[arg(short, long, default_value = "pre_confirmed")]
    block_id: String,

    /// Symbol of the token to check the balance for.
    /// Supported tokens are: strk, eth.
    /// Defaults to strk.
    #[arg(value_enum, short = 't', long, default_value_t = Token::Strk)]
    pub token: Token,
}

pub async fn get(
    args: Get,
    provider: DevnetProvider,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    let address = get_account_address(provider.clone(), &config, ui).await?;
    let block_id = get_block_id(&args.block_id)?;

    let result = provider
        .get_account_balance(address, Some(args.token.into()), Some(block_id))
        .await
        .map(|res| GetResponse {
            amount: res.amount,
            token: res.unit,
        });

    Ok(process_command_result(
        "devnet balance get",
        result,
        ui,
        None,
    ))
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
