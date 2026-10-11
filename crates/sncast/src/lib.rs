use std::num::{NonZeroU8, NonZeroU16};

use crate::helpers::account::{check_account_exists, is_devnet_account};
use crate::helpers::configuration::CastConfig;
use crate::helpers::constants::{DEFAULT_ACCOUNTS_FILE, WAIT_RETRY_INTERVAL, WAIT_TIMEOUT};
use crate::helpers::rpc::RpcArgs;
use crate::response::errors::SNCastProviderError;
use anyhow::{Context, Error, Result, anyhow, bail, ensure};
use clap::ValueEnum;
use configuration::Override;
use helpers::constants::UDC_ADDRESS;
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared::rpc::create_rpc_client;
use starknet_rust::accounts::{AccountFactory, AccountFactoryError};
use starknet_rust::core::types::ExecutionResult;
use starknet_rust::core::types::{
    BlockId, BlockTag,
    BlockTag::{Latest, PreConfirmed},
    ContractClass,
    StarknetError::{ClassHashNotFound, ContractNotFound, TransactionHashNotFound},
};
use starknet_rust::core::utils::UdcUniqueness::{NotUnique, Unique};
use starknet_rust::core::utils::{UdcUniqueSettings, UdcUniqueness};
use starknet_rust::{
    accounts::{ExecutionEncoding, SingleOwnerAccount},
    providers::{
        Provider, ProviderError,
        ProviderError::StarknetError,
        jsonrpc::{HttpTransport, JsonRpcClient},
    },
};
use starknet_types_core::felt::Felt;
use std::collections::HashMap;
use std::fmt::Display;
use std::time::Duration;
use thiserror::Error;
use url::Url;

pub mod accounts;
pub mod helpers;
pub mod response;
pub mod signers;

use crate::response::ui::UIExt;
pub use accounts::AccountType;
use conversions::byte_array::ByteArray;
use foundry_ui::UI;
pub use helpers::signer::SignerSource;
use signers::RuntimeSigner;
pub type RuntimeAccount<'a> = SingleOwnerAccount<&'a JsonRpcClient<HttpTransport>, RuntimeSigner>;

pub const MAINNET: Felt =
    Felt::from_hex_unchecked(const_hex::const_encode::<7, true>(b"SN_MAIN").as_str());

pub const SEPOLIA: Felt =
    Felt::from_hex_unchecked(const_hex::const_encode::<10, true>(b"SN_SEPOLIA").as_str());

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Network {
    Mainnet,
    Sepolia,
    Devnet,
}

impl Display for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Network::Mainnet => write!(f, "mainnet"),
            Network::Sepolia => write!(f, "sepolia"),
            Network::Devnet => write!(f, "devnet"),
        }
    }
}

impl TryFrom<Felt> for Network {
    type Error = anyhow::Error;

    fn try_from(value: Felt) -> std::result::Result<Self, Self::Error> {
        if value == MAINNET {
            Ok(Network::Mainnet)
        } else if value == SEPOLIA {
            Ok(Network::Sepolia)
        } else {
            bail!("Given network is neither Mainnet nor Sepolia")
        }
    }
}

#[derive(Clone, Copy)]
pub struct WaitForTx {
    pub wait: bool,
    pub wait_params: ValidatedWaitParams,
    pub show_ui_outputs: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub struct PartialWaitParams {
    pub timeout: Option<NonZeroU16>,
    #[serde(
        default,
        rename(serialize = "retry-interval", deserialize = "retry-interval")
    )]
    pub retry_interval: Option<NonZeroU8>,

    /// Additional data not captured by deserializer.
    #[doc(hidden)]
    #[serde(flatten, default, skip_serializing)]
    pub unknown_fields: HashMap<String, Value>,
}

impl Override for PartialWaitParams {
    fn override_with(&self, other: PartialWaitParams) -> PartialWaitParams {
        PartialWaitParams {
            timeout: other.timeout.or(self.timeout),
            retry_interval: other.retry_interval.or(self.retry_interval),
            unknown_fields: HashMap::default(),
        }
    }
}

impl TryFrom<PartialWaitParams> for ValidatedWaitParams {
    type Error = anyhow::Error;

    fn try_from(p: PartialWaitParams) -> anyhow::Result<Self> {
        let d = ValidatedWaitParams::default();
        Self::new(
            p.retry_interval.unwrap_or(d.retry_interval),
            p.timeout.unwrap_or(d.timeout),
        )
    }
}

impl PartialWaitParams {
    /// Rejects invalid params, allows not fully specified params
    pub fn validate(&self) -> anyhow::Result<()> {
        if let (Some(retry_interval), Some(timeout)) = (self.retry_interval, self.timeout) {
            ValidatedWaitParams::new(retry_interval, timeout)?;
        }
        Ok(())
    }
}

/// Effective wait params used at runtime.
/// Note: Built from [`PartialWaitParams`], not (de)serialized.
#[derive(Clone, Debug, Copy, PartialEq)]
pub struct ValidatedWaitParams {
    timeout: NonZeroU16,
    retry_interval: NonZeroU8,
}

impl ValidatedWaitParams {
    pub fn new(retry_interval: NonZeroU8, timeout: NonZeroU16) -> Result<Self> {
        let res = Self {
            timeout,
            retry_interval,
        };
        res.validate()?;
        Ok(res)
    }

    #[must_use]
    pub fn get_retries(&self) -> u16 {
        self.timeout.get() / u16::from(self.retry_interval.get())
    }

    /// Remaining time (in seconds) until timeout, given the number of retries still left to run.
    #[must_use]
    pub fn remaining_time(&self, retries_left: u16) -> u16 {
        retries_left * u16::from(self.retry_interval.get())
    }

    #[must_use]
    pub fn get_retry_interval(&self) -> NonZeroU8 {
        self.retry_interval
    }

    #[must_use]
    pub fn get_timeout(&self) -> NonZeroU16 {
        self.timeout
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            u16::from(self.retry_interval.get()) <= self.timeout.get(),
            "retry_interval cannot be greater than timeout"
        );
        Ok(())
    }
}

impl Default for ValidatedWaitParams {
    fn default() -> Self {
        Self::new(WAIT_RETRY_INTERVAL, WAIT_TIMEOUT).unwrap()
    }
}

pub fn get_provider(url: &Url) -> Result<JsonRpcClient<HttpTransport>> {
    create_rpc_client(url)
}

pub async fn get_chain_id(provider: &JsonRpcClient<HttpTransport>) -> Result<Felt> {
    provider
        .chain_id()
        .await
        .context("Failed to fetch chain_id")
}

pub async fn get_nonce(
    provider: &JsonRpcClient<HttpTransport>,
    block_id: &str,
    address: Felt,
) -> Result<Felt> {
    provider
        .get_nonce(
            get_block_id(block_id).context("Failed to obtain block id")?,
            address,
        )
        .await
        .context("Failed to get a nonce")
}

pub async fn get_account<'a>(
    config: &'a CastConfig,
    provider: &'a JsonRpcClient<HttpTransport>,
    rpc_args: &RpcArgs,
    ui: &UI,
) -> Result<RuntimeAccount<'a>> {
    let chain_id = get_chain_id(provider).await?;

    let account = &config.account;
    if account.is_empty() {
        bail!("Account name not passed nor found in snfoundry.toml");
    }
    let is_devnet_account = is_devnet_account(account);

    if is_devnet_account
        && let Some(network) = rpc_args.network
        && (network == Network::Mainnet || network == Network::Sepolia)
    {
        bail!(format!(
            "Devnet accounts cannot be used with `--network {network}`"
        ));
    }

    let repository = accounts::AccountRepository::try_new(&config.accounts_file)?;
    let accounts_file = repository.path();
    // Devnet accounts don't require an accounts file.
    // When the default accounts file is used, we don't enforce its existence.
    // When accounts file is set explicitly, it is still required to exist then.
    let uses_default_accounts_file =
        accounts_file.as_str() == shellexpand::tilde(DEFAULT_ACCOUNTS_FILE).as_ref();
    let accounts_file_required = !(is_devnet_account && uses_default_accounts_file);
    let account_name = accounts::AccountName::new(account.as_str())?;
    let exists_in_accounts_file = check_account_exists(
        &account_name,
        &accounts::ChainId::from(chain_id),
        &repository,
        accounts_file_required,
    )?;

    let (selector, devnet_url) = if is_devnet_account && !exists_in_accounts_file {
        let url = rpc_args
            .get_url(config)
            .await
            .context("Failed to get url")?;
        (accounts::AccountSelector::devnet(account)?, Some(url))
    } else {
        if is_devnet_account {
            ui.print_warning(format!(
                "Using account {account} from accounts file {accounts_file}. \
                To use an inbuilt devnet account, please rename your existing account or use an account with a different number."
            ));
            ui.print_blank_line();
        }
        (accounts::AccountSelector::named(account.clone())?, None)
    };

    accounts::AccountService::new(repository)
        .connected_account(&selector, chain_id, provider, devnet_url.as_ref(), ui)
        .await
}

pub async fn get_contract_class(
    class_hash: Felt,
    provider: &JsonRpcClient<HttpTransport>,
) -> Result<ContractClass> {
    provider
        .get_class(BlockId::Tag(BlockTag::Latest), class_hash)
        .await
        .map_err(handle_rpc_error)
        .with_context(|| format!("Couldn't retrieve contract class with hash {class_hash:#x}"))
}

pub(crate) async fn verify_account_address(
    address: Felt,
    chain_id: Felt,
    provider: &JsonRpcClient<HttpTransport>,
) -> Result<()> {
    match provider
        .get_nonce(BlockId::Tag(PreConfirmed), address)
        .await
    {
        Ok(_) => Ok(()),
        Err(error) => {
            if let StarknetError(ContractNotFound) = error {
                let chain_id = accounts::ChainId::from(chain_id);
                Err(anyhow!(
                    "Account with address {address:#x} not found on chain ID {chain_id}"
                ))
            } else {
                Err(handle_rpc_error(error))
            }
        }
    }
}

pub async fn check_class_hash_exists(
    provider: &JsonRpcClient<HttpTransport>,
    class_hash: Felt,
) -> Result<()> {
    match provider
        .get_class(BlockId::Tag(BlockTag::Latest), class_hash)
        .await
    {
        Ok(_) => Ok(()),
        Err(err) => match err {
            StarknetError(ClassHashNotFound) => Err(anyhow!(
                "Class with hash {class_hash:#x} is not declared, try using --class-hash with a hash of the declared class"
            )),
            _ => Err(handle_rpc_error(err)),
        },
    }
}

pub fn get_account_record_from_repository(
    name: &str,
    chain_id: Felt,
    repository: &accounts::AccountRepository,
) -> Result<accounts::AccountRecord> {
    if name.is_empty() {
        bail!("Account name not passed nor found in snfoundry.toml")
    }
    check_account_file_exists(repository)?;
    let chain_id = accounts::ChainId::from(chain_id);
    let mut account = repository
        .find(&chain_id, &accounts::AccountName::new(name)?)
        .map_err(|error| match error {
            accounts::AccountsError::AccountNotFound { .. } => {
                anyhow!("Account = {name} not found under chain ID = {chain_id}")
            }
            error => anyhow!(error),
        })?;

    // Resolve only the runtime copy. Repository reads and unrelated writes must retain the
    // original reference, which is relative to the accounts file rather than the invocation CWD.
    if let signers::SignerSpec::Keystore(spec) = &account.signer
        && spec.path().is_relative()
    {
        let accounts_file = std::path::absolute(repository.path())
            .map_err(anyhow::Error::from)
            .and_then(|path| Ok(camino::Utf8PathBuf::try_from(path)?))
            .context("Failed to resolve keystore path relative to accounts file")?;
        let directory = accounts_file
            .parent()
            .context("Accounts file has no parent directory")?;
        account.signer = signers::SignerSpec::Keystore(signers::KeystoreSpec::new(
            directory.join(spec.path()),
            spec.password_env().map(str::to_owned),
        ));
    }

    Ok(account)
}

pub fn check_account_file_exists(repository: &accounts::AccountRepository) -> Result<()> {
    if !repository.file_exists() {
        let path = repository.path();
        bail!(
            "Accounts file = {path} does not exist! If you do not have an account create one with `account create` command \
             or if you're using a custom accounts file, make sure to supply correct path to it with `--accounts-file` argument."
        )
    }
    Ok(())
}

pub(crate) async fn get_account_encoding(
    legacy: Option<bool>,
    class_hash: Option<Felt>,
    address: Felt,
    provider: &JsonRpcClient<HttpTransport>,
) -> Result<ExecutionEncoding> {
    if let Some(legacy) = legacy {
        Ok(map_encoding(legacy))
    } else {
        let legacy = check_if_legacy_contract(class_hash, address, provider).await?;
        Ok(map_encoding(legacy))
    }
}

pub async fn check_if_legacy_contract(
    class_hash: Option<Felt>,
    address: Felt,
    provider: &JsonRpcClient<HttpTransport>,
) -> Result<bool> {
    let contract_class = match class_hash {
        Some(class_hash) => {
            provider
                .get_class(BlockId::Tag(PreConfirmed), class_hash)
                .await
        }
        None => {
            provider
                .get_class_at(BlockId::Tag(PreConfirmed), address)
                .await
        }
    }
    .map_err(handle_rpc_error)?;

    Ok(is_legacy_contract(&contract_class))
}

pub async fn get_class_hash_by_address(
    provider: &JsonRpcClient<HttpTransport>,
    address: Felt,
) -> Result<Felt> {
    provider
        .get_class_hash_at(BlockId::Tag(PreConfirmed), address)
        .await
        .map_err(handle_rpc_error)
        .with_context(|| {
            format!("Couldn't retrieve class hash of a contract with address {address:#x}")
        })
}

#[must_use]
pub fn is_legacy_contract(contract_class: &ContractClass) -> bool {
    match contract_class {
        ContractClass::Legacy(_) => true,
        ContractClass::Sierra(_) => false,
    }
}

fn map_encoding(legacy: bool) -> ExecutionEncoding {
    if legacy {
        ExecutionEncoding::Legacy
    } else {
        ExecutionEncoding::New
    }
}

pub fn get_block_id(value: &str) -> Result<BlockId> {
    match value {
        "pre_confirmed" => Ok(BlockId::Tag(PreConfirmed)),
        "latest" => Ok(BlockId::Tag(Latest)),
        _ if value.starts_with("0x") => Ok(BlockId::Hash(Felt::from_hex(value)?)),
        _ => match value.parse::<u64>() {
            Ok(value) => Ok(BlockId::Number(value)),
            Err(_) => Err(anyhow::anyhow!(
                "Incorrect value passed for block_id = {value}. Possible values are `pre_confirmed`, `latest`, block hash (hex) and block number (u64)"
            )),
        },
    }
}

#[derive(Debug)]
pub struct ErrorData {
    pub data: ByteArray,
}

#[derive(Error, Debug)]
pub enum TransactionError {
    #[error("Transaction has been reverted = {}", .0.data)]
    Reverted(ErrorData),
}

#[derive(Error, Debug)]
pub enum WaitForTransactionError {
    #[error(transparent)]
    TransactionError(TransactionError),
    #[error("sncast timed out while waiting for transaction to succeed")]
    TimedOut,
    #[error(transparent)]
    ProviderError(#[from] SNCastProviderError),
}

pub async fn wait_for_tx(
    provider: &JsonRpcClient<HttpTransport>,
    tx_hash: Felt,
    wait_params: ValidatedWaitParams,
    ui: Option<&UI>,
) -> Result<String, WaitForTransactionError> {
    ui.inspect(|ui| ui.print_notification(format!("Transaction hash: {tx_hash:#x}")));

    wait_for_tx_with(|| provider.get_transaction_status(tx_hash), wait_params, ui).await
}

async fn wait_for_tx_with(
    mut get_status: impl AsyncFnMut() -> Result<
        starknet_rust::core::types::TransactionStatus,
        ProviderError,
    >,
    wait_params: ValidatedWaitParams,
    ui: Option<&UI>,
) -> Result<String, WaitForTransactionError> {
    let retry_interval = Duration::from_secs(wait_params.get_retry_interval().get().into());
    let retries = wait_params.get_retries();
    for i in (0..retries).rev() {
        match get_status().await {
            Ok(starknet_rust::core::types::TransactionStatus::PreConfirmed(
                ExecutionResult::Reverted { reason },
            )) => {
                return Err(WaitForTransactionError::TransactionError(
                    TransactionError::Reverted(ErrorData {
                        data: ByteArray::from(reason.as_str()),
                    }),
                ));
            }
            Ok(
                starknet_rust::core::types::TransactionStatus::AcceptedOnL2(execution_status)
                | starknet_rust::core::types::TransactionStatus::AcceptedOnL1(execution_status),
            ) => {
                return match execution_status {
                    ExecutionResult::Succeeded => Ok("Transaction accepted".to_string()),
                    ExecutionResult::Reverted { reason } => {
                        Err(WaitForTransactionError::TransactionError(
                            TransactionError::Reverted(ErrorData {
                                data: ByteArray::from(reason.as_str()),
                            }),
                        ))
                    }
                };
            }
            Ok(starknet_rust::core::types::TransactionStatus::PreConfirmed(
                ExecutionResult::Succeeded,
            )) => {
                ui.inspect(|ui| {
                    let remaining_time = wait_params.remaining_time(i);
                    ui.print_notification("Transaction status: PRE_CONFIRMED".to_string());
                    ui.print_notification(format!(
                        "Waiting for transaction to be accepted ({i} retries / {remaining_time}s left until timeout)"
                    ));
                });
            }
            Ok(
                starknet_rust::core::types::TransactionStatus::Received
                | starknet_rust::core::types::TransactionStatus::Candidate,
            )
            | Err(StarknetError(TransactionHashNotFound)) => {
                ui.inspect(|ui| {
                        let remaining_time = wait_params.remaining_time(i);
                        ui.print_notification(format!(
                            "Waiting for transaction to be accepted ({i} retries / {remaining_time}s left until timeout)"
                        ));
                    });
            }
            Err(ProviderError::RateLimited) => {
                ui.inspect(|ui| {
                    ui.print_notification(
                        "Request rate limited while waiting for transaction to be accepted"
                            .to_string(),
                    );
                });
            }
            Err(err) => return Err(WaitForTransactionError::ProviderError(err.into())),
        }

        if i > 0 {
            tokio::time::sleep(retry_interval).await;
        }
    }

    Err(WaitForTransactionError::TimedOut)
}

#[must_use]
pub fn handle_rpc_error(error: impl Into<SNCastProviderError>) -> Error {
    let err: SNCastProviderError = error.into();
    err.into()
}

#[must_use]
pub fn handle_account_factory_error<T>(err: AccountFactoryError<T::SignError>) -> anyhow::Error
where
    T: AccountFactory + Sync,
{
    match err {
        AccountFactoryError::Provider(error) => handle_rpc_error(error),
        error => anyhow!(error.to_string()),
    }
}

pub async fn handle_wait_for_tx<T>(
    provider: &JsonRpcClient<HttpTransport>,
    transaction_hash: Felt,
    return_value: T,
    wait_config: WaitForTx,
    ui: &UI,
) -> Result<T, WaitForTransactionError> {
    if wait_config.wait {
        return match wait_for_tx(
            provider,
            transaction_hash,
            wait_config.wait_params,
            wait_config.show_ui_outputs.then_some(ui),
        )
        .await
        {
            Ok(_) => Ok(return_value),
            Err(error) => Err(error),
        };
    }

    Ok(return_value)
}

#[must_use]
pub fn extract_or_generate_salt(salt: Option<Felt>) -> Felt {
    salt.unwrap_or(Felt::from(OsRng.next_u64()))
}

#[must_use]
pub fn udc_uniqueness(unique: bool, account_address: Felt) -> UdcUniqueness {
    if unique {
        Unique(UdcUniqueSettings {
            deployer_address: account_address,
            udc_contract_address: UDC_ADDRESS,
        })
    } else {
        NotUnique
    }
}

pub fn apply_optional<T, R, F: FnOnce(T, R) -> T>(initial: T, option: Option<R>, function: F) -> T {
    match option {
        Some(value) => function(initial, value),
        None => initial,
    }
}

#[macro_export]
macro_rules! apply_optional_fields {
    ($initial:expr, $( $option:expr => $setter:expr ),* ) => {
        {
            let mut value = $initial;
            $(
                value = $crate::apply_optional(value, $option, $setter);
            )*
            value
        }
    };
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU8, NonZeroU16};

    use crate::accounts::AccountRepository;
    use crate::{
        AccountType, PartialWaitParams, ValidatedWaitParams, WaitForTransactionError,
        extract_or_generate_salt, get_account_record_from_repository, get_block_id, udc_uniqueness,
        wait_for_tx_with,
    };
    use camino::Utf8PathBuf;
    use configuration::{Override, override_optional};
    use conversions::string::IntoHexStr;
    use starknet_rust::core::types::{
        BlockId,
        BlockTag::{Latest, PreConfirmed},
        ExecutionResult, Felt, TransactionStatus,
    };
    use starknet_rust::core::utils::UdcUniqueSettings;
    use starknet_rust::core::utils::UdcUniqueness::{NotUnique, Unique};
    use starknet_rust::providers::ProviderError;
    use std::time::Duration;
    use tokio::time::Instant;

    #[test]
    fn test_get_block_id() {
        let pending_block = get_block_id("pre_confirmed").unwrap();
        let latest_block = get_block_id("latest").unwrap();

        assert_eq!(pending_block, BlockId::Tag(PreConfirmed));
        assert_eq!(latest_block, BlockId::Tag(Latest));
    }

    #[tokio::test(start_paused = true)]
    async fn test_wait_for_tx_rate_limited_waits_only_between_attempts() {
        let start = Instant::now();
        let mut query_times = Vec::new();

        let result = wait_for_tx_with(
            async || {
                query_times.push(start.elapsed());
                Err(ProviderError::RateLimited)
            },
            ValidatedWaitParams::new(NonZeroU8::new(2).unwrap(), NonZeroU16::new(4).unwrap())
                .unwrap(),
            None,
        )
        .await;

        assert!(matches!(result, Err(WaitForTransactionError::TimedOut)));
        assert_eq!(query_times, [Duration::ZERO, Duration::from_secs(2)]);
        assert_eq!(start.elapsed(), Duration::from_secs(2));
    }

    #[test_case::test_case(1, 1, 1; "timeout equals retry interval")]
    #[test_case::test_case(3, 9, 3; "pending transaction")]
    #[test_case::test_case(5, 300, 60; "default wait parameters")]
    #[tokio::test(start_paused = true)]
    async fn test_wait_for_tx_pending(interval: u8, timeout: u16, expected_checks: u64) {
        let start = Instant::now();
        let mut query_times = Vec::new();
        let params = ValidatedWaitParams::new(
            NonZeroU8::new(interval).unwrap(),
            NonZeroU16::new(timeout).unwrap(),
        )
        .unwrap();

        let result = wait_for_tx_with(
            async || {
                query_times.push(start.elapsed());
                Ok(TransactionStatus::Received)
            },
            params,
            None,
        )
        .await;

        assert!(matches!(result, Err(WaitForTransactionError::TimedOut)));
        let expected_times: Vec<_> = (0..expected_checks)
            .map(|i| Duration::from_secs(i * u64::from(interval)))
            .collect();
        assert_eq!(query_times, expected_times);
        assert_eq!(start.elapsed(), *expected_times.last().unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn test_wait_for_tx_accepts_on_last_attempt() {
        let start = Instant::now();
        let mut responses = [
            Err(ProviderError::RateLimited),
            Ok(TransactionStatus::AcceptedOnL2(ExecutionResult::Succeeded)),
        ]
        .into_iter();

        let result = wait_for_tx_with(
            async || responses.next().unwrap(),
            ValidatedWaitParams::new(NonZeroU8::new(2).unwrap(), NonZeroU16::new(4).unwrap())
                .unwrap(),
            None,
        )
        .await;

        assert_eq!(result.unwrap(), "Transaction accepted");
        assert_eq!(start.elapsed(), Duration::from_secs(2));
    }

    #[test]
    fn test_get_block_id_hex() {
        let block = get_block_id("0x0").unwrap();

        assert_eq!(
            block,
            BlockId::Hash(
                Felt::from_hex(
                    "0x0000000000000000000000000000000000000000000000000000000000000000"
                )
                .unwrap()
            )
        );
    }

    #[test]
    fn test_get_block_id_num() {
        let block = get_block_id("0").unwrap();

        assert_eq!(block, BlockId::Number(0));
    }

    #[test]
    fn test_get_block_id_invalid() {
        let block = get_block_id("mariusz").unwrap_err();
        assert!(block
            .to_string()
            .contains("Incorrect value passed for block_id = mariusz. Possible values are `pre_confirmed`, `latest`, block hash (hex) and block number (u64)"));
    }

    #[test]
    fn test_generate_salt() {
        let salt = extract_or_generate_salt(None);

        assert!(salt >= Felt::ZERO);
    }

    #[test]
    fn test_extract_salt() {
        let salt = extract_or_generate_salt(Some(Felt::THREE));

        assert_eq!(salt, Felt::THREE);
    }

    #[test]
    fn test_udc_uniqueness_unique() {
        let uniqueness = udc_uniqueness(true, Felt::ONE);

        assert!(matches!(uniqueness, Unique(UdcUniqueSettings { .. })));
    }

    #[test]
    fn test_udc_uniqueness_not_unique() {
        let uniqueness = udc_uniqueness(false, Felt::ONE);

        assert!(matches!(uniqueness, NotUnique));
    }

    #[test]
    fn test_partial_wait_params_override_with() {
        let base = PartialWaitParams {
            timeout: NonZeroU16::new(200),
            retry_interval: NonZeroU8::new(5),
            ..Default::default()
        };
        let other = PartialWaitParams {
            timeout: NonZeroU16::new(300),
            retry_interval: None,
            ..Default::default()
        };
        let overridden = base.override_with(other);
        assert_eq!(overridden.timeout, NonZeroU16::new(300));
        assert_eq!(overridden.retry_interval, NonZeroU8::new(5));

        let base2 = PartialWaitParams {
            timeout: None,
            retry_interval: NonZeroU8::new(5),
            ..Default::default()
        };
        let other2 = PartialWaitParams {
            timeout: NonZeroU16::new(200),
            retry_interval: None,
            ..Default::default()
        };
        let overridden2 = base2.override_with(other2);
        assert_eq!(overridden2.timeout, NonZeroU16::new(200));
        assert_eq!(overridden2.retry_interval, NonZeroU8::new(5));
    }

    #[test]
    fn test_wait_params_override_optional() {
        let base = PartialWaitParams {
            timeout: NonZeroU16::new(200),
            retry_interval: NonZeroU8::new(5),
            ..Default::default()
        };
        let other = PartialWaitParams {
            timeout: None,
            retry_interval: NonZeroU8::new(5),
            ..Default::default()
        };
        assert_eq!(
            override_optional(Some(base.clone()), Some(other.clone())),
            Some(PartialWaitParams {
                timeout: NonZeroU16::new(200),
                retry_interval: NonZeroU8::new(5),
                ..Default::default()
            })
        );
        assert_eq!(
            override_optional::<PartialWaitParams>(None, Some(other.clone())),
            Some(other)
        );
        assert_eq!(override_optional(Some(base.clone()), None), Some(base));
        assert_eq!(override_optional::<PartialWaitParams>(None, None), None);
    }

    #[test]
    fn test_get_account_record_from_repository() {
        let account = get_account_record_from_repository(
            "user1",
            Felt::from_bytes_be_slice("SN_SEPOLIA".as_bytes()),
            &AccountRepository::try_new(&Utf8PathBuf::from("tests/data/accounts/accounts.json"))
                .unwrap(),
        )
        .unwrap();
        let private_key = account
            .signer
            .private_key()
            .expect("Private key should exist");
        assert_eq!(
            private_key.into_hex_string(),
            "0xffd33878eed7767e7c546ce3fc026295"
        );
        assert_eq!(
            account.public_key.into_hex_string(),
            "0x17b62d16ee2b9b5ccd3320e2c0b234dfbdd1d01d09d0aa29ce164827cddf46a"
        );
        assert_eq!(
            account.address.into_hex_string(),
            "0xf6ecd22832b7c3713cfa7826ee309ce96a2769833f093795fafa1b8f20c48b"
        );
        assert_eq!(
            account.salt.map(IntoHexStr::into_hex_string),
            Some("0x14b6b215424909f34f417ddd7cbaca48de2d505d03c92467367d275e847d252".to_string())
        );
        assert_eq!(account.deployed, Some(true));
        assert_eq!(account.class_hash, None);
        assert_eq!(account.legacy, None);
        assert_eq!(account.account_type, Some(AccountType::OpenZeppelin));
    }

    #[test_case::test_case(false, false; "relative key and repository")]
    #[test_case::test_case(false, true; "relative key and absolute repository")]
    #[test_case::test_case(true, false; "absolute key and relative repository")]
    #[test_case::test_case(true, true; "absolute key and repository")]
    fn keystore_references_are_resolved_only_for_runtime(
        absolute_key: bool,
        absolute_repository: bool,
    ) {
        use crate::accounts::{AccountName, ChainId};
        use crate::signers::SignerSpec;
        use serde_json::json;

        let cwd = Utf8PathBuf::try_from(std::env::current_dir().unwrap()).unwrap();
        // The relative-repository cases open the accounts file by a path relative
        // to the CWD (`strip_prefix` below), which only works if the file is inside the CWD.
        let directory = tempfile::tempdir_in(&cwd).unwrap();
        let directory = camino::Utf8Path::from_path(directory.path()).unwrap();
        let accounts_path = directory.join("accounts.json");
        // The absolute path contains `..` to check that it isn't normalized.
        let key_path = if absolute_key {
            directory.join("keys/../alice.json")
        } else {
            Utf8PathBuf::from("keys/alice.json")
        };
        let signer = json!({
            "type": "keystore", "path": key_path, "password_env": "ALICE_PASSWORD"
        });
        let mut accounts: serde_json::Value =
            serde_json::from_str(include_str!("../tests/data/accounts/accounts.json")).unwrap();
        accounts["accounts"]["SN_SEPOLIA"]["user1"]["signer"] = signer.clone();
        let original = serde_json::to_vec(&accounts).unwrap();
        std::fs::write(&accounts_path, &original).unwrap();
        let repository = AccountRepository::try_new(if absolute_repository {
            &accounts_path
        } else {
            accounts_path.strip_prefix(&cwd).unwrap()
        })
        .unwrap();

        // Resolving a reference must not require the keystore to exist or normalize absolute paths.
        let account =
            get_account_record_from_repository("user1", crate::SEPOLIA, &repository).unwrap();
        let SignerSpec::Keystore(spec) = account.signer else {
            panic!("expected keystore signer")
        };
        let expected = if absolute_key {
            key_path.clone()
        } else {
            directory.join(&key_path)
        };
        assert_eq!(spec.path(), expected);
        assert_eq!(spec.password_env(), Some("ALICE_PASSWORD"));
        assert_eq!(std::fs::read(&accounts_path).unwrap(), original);

        let chain = ChainId::from(crate::SEPOLIA);
        let name = AccountName::new("user1").unwrap();
        let SignerSpec::Keystore(raw) = repository.find(&chain, &name).unwrap().signer else {
            panic!("expected keystore signer")
        };
        assert_eq!(raw.path(), key_path);
        repository
            .update_record(&chain, &AccountName::new("oz").unwrap(), |record| {
                record.deployed = Some(true);
                Ok(())
            })
            .unwrap();
        let persisted: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&accounts_path).unwrap()).unwrap();
        assert_eq!(
            persisted["accounts"]["SN_SEPOLIA"]["user1"]["signer"],
            signer
        );
    }

    #[test]
    fn test_get_account_data_wrong_chain_id() {
        let account = get_account_record_from_repository(
            "user1",
            Felt::from_hex("0x435553544f4d5f434841494e5f4944")
                .expect("Failed to convert chain id from hex"),
            &AccountRepository::try_new(&Utf8PathBuf::from("tests/data/accounts/accounts.json"))
                .unwrap(),
        );
        let err = account.unwrap_err();
        assert!(
            err.to_string()
                .contains("Account = user1 not found under chain ID = CUSTOM_CHAIN_ID")
        );
    }
}
