use anyhow::{Context, Result, anyhow};
use clap::Args;
use conversions::IntoConv;
use conversions::padded_felt::PaddedFelt;
use foundry_ui::{Message, UI};
use scarb_metadata::PackageMetadata;
use serde::Serialize;
use shared::rpc::get_starknet_version;
use sncast::helpers::artifacts::resolve_contract_artifacts;
use sncast::helpers::command::process_command_result;
use sncast::helpers::configuration::CastConfig;
use sncast::helpers::dry_run::DryRunArgs;
use sncast::helpers::fee::{FeeArgs, FeeSettings};
use sncast::helpers::rpc::{RpcArgs, generate_network_flag};
use sncast::helpers::scarb_utils::{
    BuildConfig, assert_manifest_path_exists, build_and_load_artifacts, get_package_metadata,
};
use sncast::response::cast_message::{SncastCommandMessage, SncastMessage};
use sncast::response::declare::{
    AlreadyDeclaredResponse, DeclareResponse, DeclareTransactionResponse, DeployCommandMessage,
};
use sncast::response::errors::{
    SNCastProviderError, SNCastStarknetError, StarknetCommandError, handle_starknet_command_error,
};
use sncast::response::explorer_link::{OutputLink, block_explorer_link_if_allowed};
use sncast::response::ui::UIExt;
use sncast::response::verify::VerifyResponse;
use sncast::{WaitForTx, apply_optional_fields, get_account, handle_wait_for_tx};
use starknet_rust::accounts::AccountError::Provider;
use starknet_rust::accounts::{ConnectedAccount, DeclarationV3};
use starknet_rust::core::types::{
    ContractExecutionError, DeclareTransactionResult, StarknetError, TransactionExecutionErrorData,
};
use starknet_rust::providers::{Provider as _, ProviderError};
use starknet_rust::{
    accounts::{Account, SingleOwnerAccount},
    core::types::contract::{AbiEntry, CompiledClass, SierraClass},
    providers::jsonrpc::{HttpTransport, JsonRpcClient},
    signers::Signer,
};
use starknet_types_core::felt::Felt;
use std::process::ExitCode;
use std::sync::Arc;
use universal_sierra_compiler_api::compile_contract_sierra;

use crate::starknet_commands::verify::explorer::ContractIdentifier;
use crate::starknet_commands::verify::{
    Verifier, VerifyCommonArgs, resolve_verification_network, starkscan, verify_contract,
};
use shared::utils::contract_name_from_module_path;

/// Common args shared by declare command variants.
#[derive(Args)]
pub struct DeclareCommonArgs {
    #[command(flatten)]
    pub fee_args: FeeArgs,

    #[command(flatten)]
    pub dry_run_args: DryRunArgs,

    /// Nonce of the transaction. If not provided, nonce will be set automatically
    #[arg(short, long)]
    pub nonce: Option<Felt>,
}

#[derive(Args)]
#[command(about = "Declare a contract to starknet", long_about = None)]
#[command(mut_arg("verifier", |arg| arg.required(false)))]
#[command(mut_arg("dry_run", |arg| arg.conflicts_with("VerifyCommonArgs")))]
pub struct Declare {
    /// Contract name or module tree path
    #[arg(short = 'c', long)]
    pub contract_name: String,

    /// Specifies scarb package to be used
    #[arg(long)]
    pub package: Option<String>,

    /// If passed, omits ABI from the declared Sierra class. This changes the resulting class hash
    #[arg(long)]
    pub no_abi: bool,

    /// If the class is already declared, return its class hash instead of an error
    #[arg(long = "skip-if-declared", conflicts_with = "dry_run")]
    pub skip_if_declared: bool,

    #[command(flatten)]
    pub common: DeclareCommonArgs,

    #[command(flatten)]
    pub rpc: RpcArgs,

    #[command(flatten)]
    pub verify: Option<VerifyCommonArgs>,
}

pub async fn declare(
    args: Declare,
    mut wait_config: WaitForTx,
    config: CastConfig,
    ui: &UI,
) -> Result<ExitCode> {
    if let Some(verification) = &args.verify {
        verification.validate_target_name()?;
        // Force waiting for declaration before verification
        wait_config.wait = true;
    }

    let provider = args.rpc.get_provider(&config, ui).await?;
    let account = get_account(&config, &provider, &args.rpc, ui).await?;
    let scarb_toml_path = assert_manifest_path_exists()?;
    let package = get_package_metadata(&scarb_toml_path, &args.package)?;
    let package = match &args.verify {
        Some(verification) if matches!(verification.verifier, Verifier::Starkscan) => {
            starkscan::package_for_target(&package, verification.target_name.as_deref())?
        }
        _ => package,
    };

    let artifacts = build_and_load_artifacts(
        &package,
        &BuildConfig {
            scarb_toml_path,
            json: ui.is_json(),
            profile: config.scarb_profile.clone(),
        },
        ui,
    )
    .context("Failed to build contract")?;

    let contract_artifacts = resolve_contract_artifacts(&args.contract_name, &artifacts)?;

    let contract_definition: SierraClass = serde_json::from_str(&contract_artifacts.sierra)
        .context("Failed to parse sierra artifact")?;
    let casm_contract_definition: CompiledClass =
        serde_json::from_str(&contract_artifacts.casm).context("Failed to parse casm artifact")?;

    let result = declare_with_artifacts(
        contract_definition.clone(),
        casm_contract_definition,
        args.common,
        args.no_abi,
        &account,
        wait_config,
        args.skip_if_declared,
        ui,
    )
    .await
    .map_err(handle_starknet_command_error)?;

    match result {
        DeclareResponse::DryRun(response) => {
            Ok(process_command_result("declare", Ok(response), ui, None))
        }
        DeclareResponse::Success(mut response) => {
            if let Some(verify_args) = args.verify {
                response.verification_message = verify_declared_class(
                    verify_args,
                    response.class_hash.0,
                    &args.contract_name,
                    args.package,
                    &package,
                    &provider,
                    &args.rpc,
                    &config,
                    ui,
                )
                .await;
            }

            finalize_declare_response(
                response.class_hash,
                response,
                &provider,
                &args.rpc,
                &config,
                ui,
                &contract_definition.abi,
                args.no_abi,
            )
            .await
        }
        DeclareResponse::AlreadyDeclared(response) => {
            if args.verify.is_some() {
                ui.print_warning(
                    "Contract verification is skipped because the class is already declared",
                );
            }

            finalize_declare_response(
                response.class_hash,
                response,
                &provider,
                &args.rpc,
                &config,
                ui,
                &contract_definition.abi,
                args.no_abi,
            )
            .await
        }
    }
}

#[expect(clippy::too_many_arguments)]
async fn finalize_declare_response<T>(
    class_hash: PaddedFelt,
    response: T,
    provider: &JsonRpcClient<HttpTransport>,
    rpc: &RpcArgs,
    config: &CastConfig,
    ui: &UI,
    abi: &[AbiEntry],
    no_abi: bool,
) -> Result<ExitCode>
where
    T: SncastCommandMessage + OutputLink + Serialize + Clone,
    SncastMessage<T>: Message,
{
    let response = Ok(response);
    let block_explorer_link =
        block_explorer_link_if_allowed(&response, provider.chain_id().await?, config).await;
    let res = process_command_result("declare", response, ui, block_explorer_link);

    let deploy_message = DeployCommandMessage::new(
        abi,
        no_abi,
        class_hash,
        &config.account,
        &config.accounts_file,
        generate_network_flag(rpc, config),
    )?;
    ui.print_notification(deploy_message);

    Ok(res)
}

#[expect(clippy::result_large_err)]
pub fn compile_sierra_to_casm(
    sierra_class: &SierraClass,
) -> Result<CompiledClass, StarknetCommandError> {
    let casm_json: String = serde_json::to_string(
        &compile_contract_sierra(
            &serde_json::to_value(sierra_class)
                .with_context(|| "Failed to convert sierra to JSON value".to_string())?,
        )
        .with_context(|| "Failed to compile sierra to casm".to_string())?,
    )
    .expect("serialization should succeed");

    let casm: CompiledClass = serde_json::from_str(&casm_json)
        .with_context(|| "Failed to deserialize casm JSON into CompiledClass".to_string())?;
    Ok(casm)
}

#[expect(clippy::too_many_lines)]
#[expect(clippy::too_many_arguments)]
#[expect(clippy::result_large_err)]
pub async fn declare_with_artifacts<S>(
    mut sierra_class: SierraClass,
    compiled_casm: CompiledClass,
    common: DeclareCommonArgs,
    no_abi: bool,
    account: &SingleOwnerAccount<&JsonRpcClient<HttpTransport>, S>,
    wait_config: WaitForTx,
    skip_on_already_declared: bool,
    ui: &UI,
) -> Result<DeclareResponse, StarknetCommandError>
where
    S: Signer + Sync + Send,
{
    let starknet_version = get_starknet_version(account.provider()).await?;
    let hash_function = CompiledClass::hash_function_from_starknet_version(&starknet_version)
        .ok_or(anyhow!("Unsupported Starknet version: {starknet_version}"))?;
    let casm_class_hash = compiled_casm
        .class_hash_with_hash_function(hash_function)
        .map_err(anyhow::Error::from)?;

    if no_abi {
        sierra_class.abi.clear();
    }

    let class_hash = sierra_class.class_hash().map_err(anyhow::Error::from)?;

    let declaration = account.declare_v3(
        Arc::new(sierra_class.flatten().map_err(anyhow::Error::from)?),
        casm_class_hash,
    );

    if common.dry_run_args.dry_run {
        return common
            .dry_run_args
            .estimate(|| declaration.estimate_fee())
            .await
            .map(DeclareResponse::DryRun)
            .map_err(|e| {
                StarknetCommandError::from(anyhow!("Failed to estimate fee for dry run: {e}"))
            });
    }

    let fee_settings = if common.fee_args.max_fee.is_some() {
        let fee_estimate = declaration
            .estimate_fee()
            .await
            .map_err(|error| anyhow!("Failed to estimate fee: {error}"))?;
        common.fee_args.try_into_fee_settings(Some(&fee_estimate))
    } else {
        common.fee_args.try_into_fee_settings(None)
    };

    let FeeSettings {
        l1_gas,
        l1_gas_price,
        l2_gas,
        l2_gas_price,
        l1_data_gas,
        l1_data_gas_price,
        tip,
    } = fee_settings?;

    let declaration = apply_optional_fields!(
        declaration,
        l1_gas => DeclarationV3::l1_gas,
        l1_gas_price => DeclarationV3::l1_gas_price,
        l2_gas => DeclarationV3::l2_gas,
        l2_gas_price => DeclarationV3::l2_gas_price,
        l1_data_gas => DeclarationV3::l1_data_gas,
        l1_data_gas_price => DeclarationV3::l1_data_gas_price,
        tip => DeclarationV3::tip,
        common.nonce => DeclarationV3::nonce
    );

    let declared = declaration.send().await;

    match declared {
        Ok(DeclareTransactionResult {
            transaction_hash,
            class_hash,
        }) => handle_wait_for_tx(
            account.provider(),
            transaction_hash,
            DeclareResponse::Success(DeclareTransactionResponse {
                class_hash: class_hash.into_(),
                transaction_hash: transaction_hash.into_(),
                verification_message: None,
            }),
            wait_config,
            ui,
        )
        .await
        .map_err(StarknetCommandError::from),
        Err(Provider(ProviderError::StarknetError(StarknetError::ClassAlreadyDeclared)))
            if skip_on_already_declared =>
        {
            Ok(DeclareResponse::AlreadyDeclared(AlreadyDeclaredResponse {
                class_hash: class_hash.into_(),
            }))
        }
        Err(Provider(ProviderError::StarknetError(StarknetError::ClassAlreadyDeclared))) => Err(
            StarknetCommandError::ProviderError(SNCastProviderError::StarknetError(
                SNCastStarknetError::ClassAlreadyDeclared(class_hash.into_()),
            )),
        ),
        Err(Provider(ProviderError::StarknetError(StarknetError::TransactionExecutionError(
            TransactionExecutionErrorData {
                execution_error: ContractExecutionError::Message(message),
                ..
            },
        )))) if message.contains("is already declared") => {
            if skip_on_already_declared {
                Ok(DeclareResponse::AlreadyDeclared(AlreadyDeclaredResponse {
                    class_hash: class_hash.into_(),
                }))
            } else {
                Err(StarknetCommandError::ProviderError(
                    SNCastProviderError::StarknetError(SNCastStarknetError::ClassAlreadyDeclared(
                        class_hash.into_(),
                    )),
                ))
            }
        }
        Err(Provider(ProviderError::StarknetError(error))) => Err(
            StarknetCommandError::ProviderError(SNCastProviderError::StarknetError(
                SNCastStarknetError::from_starknet_error_with_account(
                    error,
                    account.address().into_(),
                ),
            )),
        ),
        Err(Provider(error)) => Err(StarknetCommandError::ProviderError(error.into())),
        Err(error) => Err(anyhow!(format!("Unexpected error occurred: {error}")).into()),
    }
}

#[expect(clippy::too_many_arguments)]
async fn verify_declared_class(
    verify_args: VerifyCommonArgs,
    class_hash: Felt,
    contract_name: &str,
    package: Option<String>,
    package_metadata: &PackageMetadata,
    provider: &JsonRpcClient<HttpTransport>,
    rpc: &RpcArgs,
    config: &CastConfig,
    ui: &UI,
) -> Option<String> {
    match verify_after_declare(
        verify_args,
        class_hash,
        contract_name,
        package,
        package_metadata,
        provider,
        rpc,
        config,
        ui,
    )
    .await
    {
        Ok(VerifyResponse { message }) => Some(message),
        Err(e) => {
            ui.print_command_error("declare", format!("Failed to verify the contract: {e}"));
            None
        }
    }
}

#[expect(clippy::too_many_arguments)]
async fn verify_after_declare(
    verify_args: VerifyCommonArgs,
    class_hash: Felt,
    contract_name: &str,
    package: Option<String>,
    package_metadata: &PackageMetadata,
    provider: &JsonRpcClient<HttpTransport>,
    rpc: &RpcArgs,
    config: &CastConfig,
    ui: &UI,
) -> Result<VerifyResponse> {
    let workspace_dir = package_metadata
        .manifest_path
        .parent()
        .ok_or(anyhow!("Failed to obtain workspace dir"))?;

    let network = resolve_verification_network(rpc, provider, config).await?;

    let starkscan = matches!(
        verify_args.verifier,
        crate::starknet_commands::verify::Verifier::Starkscan
    );
    verify_contract(
        verify_args,
        ContractIdentifier::ClassHash {
            class_hash: class_hash.to_fixed_hex_string(),
        },
        if starkscan {
            contract_name.to_string()
        } else {
            contract_name_from_module_path(contract_name).to_string()
        },
        package,
        provider,
        network,
        workspace_dir.to_path_buf(),
        &config.scarb_profile,
        ui,
    )
    .await
}
