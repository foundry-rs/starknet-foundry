use anyhow::Result;
use clap::Args;
use foundry_ui::UI;
use sncast::get_block_id;
use sncast::helpers::command::process_command_result;
use sncast::helpers::configuration::CastConfig;
use sncast::helpers::rpc::RpcArgs;
use sncast::response::errors::{StarknetCommandError, handle_starknet_command_error};
use sncast::response::get::block::BlockResponse;
use starknet_rust::providers::jsonrpc::HttpTransport;
use starknet_rust::providers::{JsonRpcClient, Provider};
use std::process::ExitCode;

#[derive(Debug, Args)]
#[command(about = "Get a block with transaction hashes")]
pub struct Block {
    /// Block identifier on which the block should be fetched.
    /// Possible values: `pre_confirmed`, `latest`, `l1_accepted`, block hash (0x prefixed string)
    /// and block number (u64)
    #[arg(default_value = "pre_confirmed")]
    pub id: String,

    /// Retrieve full transactions instead of only their hashes
    #[arg(long)]
    pub full: bool,

    /// Retrieve transactions receipts instead of only their hashes
    #[arg(long, conflicts_with = "full")]
    pub receipts: bool,

    #[command(flatten)]
    pub rpc: RpcArgs,
}

pub async fn block(block: Block, config: CastConfig, ui: &UI) -> Result<ExitCode> {
    let provider = block.rpc.get_provider(&config, ui).await?;

    let result = get_block(&provider, &block.id, block.full, block.receipts)
        .await
        .map_err(handle_starknet_command_error);

    Ok(process_command_result("get block", result, ui, None))
}

#[expect(clippy::result_large_err)]
async fn get_block(
    provider: &JsonRpcClient<HttpTransport>,
    block_id: &str,
    full: bool,
    receipts: bool,
) -> Result<BlockResponse, StarknetCommandError> {
    let block_id = get_block_id(block_id)?;

    let block = if receipts {
        provider
            .get_block_with_receipts(block_id, None)
            .await
            .map(BlockResponse::WithReceipts)
    } else if full {
        provider
            .get_block_with_txs(block_id, None)
            .await
            .map(BlockResponse::WithTxs)
    } else {
        provider
            .get_block_with_tx_hashes(block_id)
            .await
            .map(BlockResponse::WithTxHashes)
    }
    .map_err(|err| StarknetCommandError::ProviderError(err.into()))?;

    Ok(block)
}
