use crate::Arguments;
use crate::starknet_commands::utils::felt_or_id::ContractAddress;
use anyhow::Result;
use clap::Args;
use sncast::helpers::block_id;
use sncast::helpers::rpc::RpcArgs;
use sncast::response::call::CallResponse;
use sncast::response::errors::StarknetCommandError;
use starknet_rust::core::types::{BlockId, FunctionCall};
use starknet_rust::providers::jsonrpc::HttpTransport;
use starknet_rust::providers::{JsonRpcClient, Provider};
use starknet_types_core::felt::Felt;

#[derive(Args)]
#[command(about = "Call a contract instance on Starknet", long_about = None)]
pub struct Call {
    /// Address of the called contract (hex, decimal, or @alias from snfoundry.toml)
    #[arg(short = 'd', long)]
    pub contract_address: ContractAddress,

    /// Name of the contract function to be called
    #[arg(short, long)]
    pub function: String,

    #[command(flatten)]
    pub arguments: Arguments,

    /// Block identifier on which call should be performed.
    /// Possible values: `pre_confirmed`, `latest`, `l1_accepted`, block hash (0x prefixed string)
    /// and block number (u64)
    #[arg(short, long, default_value = "pre_confirmed")]
    pub block_id: block_id::BlockId,

    #[command(flatten)]
    pub rpc: RpcArgs,
}

#[expect(clippy::result_large_err)]
pub async fn call(
    contract_address: Felt,
    entry_point_selector: Felt,
    calldata: Vec<Felt>,
    provider: &JsonRpcClient<HttpTransport>,
    block_id: &BlockId,
) -> Result<CallResponse, StarknetCommandError> {
    let function_call = FunctionCall {
        contract_address,
        entry_point_selector,
        calldata,
    };
    let res = provider.call(function_call, block_id).await;

    match res {
        Ok(response) => Ok(CallResponse { response }),
        Err(error) => Err(StarknetCommandError::ProviderError(error.into())),
    }
}
