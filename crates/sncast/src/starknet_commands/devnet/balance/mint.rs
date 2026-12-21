use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use foundry_ui::UI;
use primitive_types::U256;
use sncast::{
    helpers::{
        command::process_command_result, configuration::CastConfig,
        devnet::provider::DevnetProvider, token::Token,
    },
    response::devnet::balance::mint::MintResponse,
};

use super::get_account_address;

#[derive(Args, Debug)]
pub struct Mint {
    /// Symbol of the token to mint.
    /// Supported tokens are: strk, eth.
    /// Defaults to strk.
    #[arg(value_enum, short = 't', long, default_value_t = Token::Strk)]
    pub token: Token,

    /// Amount of tokens to mint.
    #[arg(value_parser = U256::from_dec_str)]
    pub amount: U256,
}

pub async fn mint(
    args: Mint,
    provider: DevnetProvider,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    let address = get_account_address(provider.clone(), &config, ui).await?;

    let result = provider
        .mint(address, args.amount, Some(args.token.into()))
        .await
        .map(|res| MintResponse {
            new_balance: res.new_balance,
            token: res.unit,
            tx_hash: res.tx_hash,
        });

    Ok(process_command_result(
        "devnet balance mint",
        result,
        ui,
        None,
    ))
}
