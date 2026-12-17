use crate::starknet_commands::utils::felt_or_id::ContractAddress;
use clap::Args;
use conversions::IntoConv;
use foundry_ui::UI;
use sncast::helpers::block_id;
use sncast::helpers::command::process_command_result;
use sncast::helpers::configuration::CastConfig;
use sncast::helpers::rpc::RpcArgs;
use sncast::response::errors::{StarknetCommandError, handle_starknet_command_error};
use sncast::response::explorer_link::block_explorer_link_if_allowed;
use sncast::response::get::class_hash_at::ClassHashAtResponse;
use starknet_rust::core::types::BlockId;
use starknet_rust::providers::jsonrpc::HttpTransport;
use starknet_rust::providers::{JsonRpcClient, Provider};
use starknet_types_core::felt::Felt;
use std::process::ExitCode;

#[derive(Debug, Args)]
#[command(about = "Get the class hash of a contract deployed at a given address")]
pub struct ClassHashAt {
    /// Address of the contract (hex, decimal, or @alias from snfoundry.toml)
    pub contract_address: ContractAddress,

    /// Block identifier on which class hash should be fetched.
    /// Possible values: `pre_confirmed`, `latest`, `l1_accepted`, block hash (0x prefixed string)
    /// and block number (u64)
    #[arg(short, long, default_value = "pre_confirmed")]
    pub block_id: block_id::BlockId,

    #[command(flatten)]
    pub rpc: RpcArgs,
}

pub async fn class_hash_at(
    args: ClassHashAt,
    config: CastConfig,
    ui: &UI,
) -> anyhow::Result<ExitCode> {
    let contract_address = args.contract_address.resolve(&config)?;
    let block_id = args.block_id.into();

    let provider = args.rpc.get_provider(&config, ui).await?;

    let result = get_class_hash_at(&provider, contract_address, block_id)
        .await
        .map_err(handle_starknet_command_error);

    let chain_id = provider.chain_id().await?;
    let block_explorer_link = block_explorer_link_if_allowed(&result, chain_id, &config).await;

    Ok(process_command_result(
        "get class-hash-at",
        result,
        ui,
        block_explorer_link,
    ))
}

#[expect(clippy::result_large_err)]
async fn get_class_hash_at(
    provider: &JsonRpcClient<HttpTransport>,
    contract_address: Felt,
    block_id: BlockId,
) -> Result<ClassHashAtResponse, StarknetCommandError> {
    let class_hash = provider
        .get_class_hash_at(block_id, contract_address)
        .await
        .map_err(|err| StarknetCommandError::ProviderError(err.into()))?;

    Ok(ClassHashAtResponse {
        class_hash: class_hash.into_(),
    })
}
