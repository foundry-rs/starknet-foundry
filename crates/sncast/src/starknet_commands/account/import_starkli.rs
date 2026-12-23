use crate::starknet_commands::account::{
    generate_add_profile_message, profile_exists, save_account,
};
use anyhow::{Context, Result, bail, ensure};
use camino::{Utf8Path, Utf8PathBuf};
use clap::Args;
use configuration::resolve_config_file;
use foundry_ui::UI;
use sncast::accounts::{AccountName, AccountRecord, AccountRepository, AccountType, ChainId};
use sncast::compat::starkli;
use sncast::helpers::configuration::CastConfig;
use sncast::helpers::rpc::RpcArgs;
use sncast::response::account::import::AccountImportResponse;
use sncast::signers::{KeystoreSpec, SignerSpec, keystore_password, parse_password_env_name};
use sncast::{check_if_legacy_contract, get_chain_id, handle_rpc_error};
use starknet_rust::core::types::{BlockId, BlockTag, FunctionCall, StarknetError};
use starknet_rust::macros::selector;
use starknet_rust::providers::jsonrpc::{HttpTransport, JsonRpcClient};
use starknet_rust::providers::{Provider, ProviderError};
use starknet_types_core::felt::Felt;

/// Convert a starkli account/keystore pair into a native sncast account.
#[derive(Args, Debug)]
pub struct ImportStarkli {
    /// Name of the native account to create
    #[arg(short, long)]
    pub name: Option<String>,

    /// Path to the starkli JSON account file
    #[arg(long)]
    pub account_file: Utf8PathBuf,

    /// Path to the starkli encrypted keystore
    #[arg(long)]
    pub keystore: Utf8PathBuf,

    /// Environment variable containing the keystore password
    #[arg(long, value_parser = parse_password_env_name)]
    pub keystore_password_env: Option<String>,

    /// Add a profile with this name to snfoundry.toml
    #[arg(long)]
    pub add_profile: Option<String>,

    #[command(flatten)]
    pub rpc: RpcArgs,

    /// Do not prompt to make the imported account the default
    #[arg(long)]
    pub silent: bool,
}

pub async fn import_starkli(
    repository: &AccountRepository,
    provider: &JsonRpcClient<HttpTransport>,
    import: &ImportStarkli,
    config: &CastConfig,
    ui: &UI,
) -> Result<AccountImportResponse> {
    if let Some(profile_name) = import.add_profile.as_deref() {
        ensure!(
            !profile_exists(Some(profile_name), &resolve_config_file())?,
            "Failed to add profile = {profile_name} to the snfoundry.toml. Profile already exists"
        );
    }

    let credential_spec = KeystoreSpec::new(
        import.keystore.clone(),
        import.keystore_password_env.clone(),
    );

    // Parse the account file before prompting for the password and decrypting the keystore.
    let mut account = native_account_from_starkli(
        &import.account_file,
        &import.keystore,
        import.keystore_password_env.clone(),
    )?;

    let chain_id = get_chain_id(provider).await?;

    // Check the name before prompting for the password and decrypting the keystore.
    if let Some(name) = import.name.as_deref() {
        repository.ensure_name_available(&ChainId::from(chain_id), &AccountName::new(name)?)?;
    }

    let password = keystore_password(&credential_spec)?;
    starkli::verify_keystore(&import.keystore, &password, account.public_key)?;

    let address = account.address;
    let class_hash = match provider
        .get_class_hash_at(BlockId::Tag(BlockTag::PreConfirmed), address)
        .await
    {
        Ok(class_hash) => class_hash,
        Err(ProviderError::StarknetError(StarknetError::ContractNotFound)) => bail!(
            "Account {address:#x} is not deployed. Deploy it with starkli first, or create a new account with `sncast account create`"
        ),
        Err(error) => return Err(handle_rpc_error(error)),
    };

    if let Some(from_file) = account.class_hash {
        ensure!(
            from_file == class_hash,
            "Incorrect class hash {from_file:#x} for account address {address:#x} was provided. The class hash of the deployed account is {class_hash:#x}"
        );
    }

    if account.account_type == Some(AccountType::Ready) {
        ensure!(
            get_guardian(provider, address).await? == Felt::ZERO,
            "Argent accounts with a guardian are not supported"
        );
    }

    account.legacy = Some(check_if_legacy_contract(Some(class_hash), address, provider).await?);
    account.deployed = Some(true);
    account.class_hash = Some(class_hash);

    let account_name = save_account(import.name.as_deref(), repository, chain_id, account, ui)?;

    let add_profile = generate_add_profile_message(
        import.add_profile.as_ref(),
        &import.rpc,
        account_name.as_str(),
        repository.path(),
        config,
    )?;

    Ok(AccountImportResponse {
        add_profile,
        account_name: account_name.into(),
    })
}

/// Reads the guardian of a deployed Argent account from the network.
///
/// The guardian stored in the starkli file can be stale, since it can be changed on-chain.
/// Cairo 1 Argent accounts expose `get_guardian`, Cairo 0 ones expose `getGuardian`.
async fn get_guardian(provider: &JsonRpcClient<HttpTransport>, address: Felt) -> Result<Felt> {
    for (entry_point, entry_point_selector) in [
        ("get_guardian", selector!("get_guardian")),
        ("getGuardian", selector!("getGuardian")),
    ] {
        let call = FunctionCall {
            contract_address: address,
            entry_point_selector,
            calldata: vec![],
        };
        match provider
            .call(call, BlockId::Tag(BlockTag::PreConfirmed))
            .await
        {
            Ok(result) => {
                return result.first().copied().with_context(|| {
                    format!("`{entry_point}` of account {address:#x} returned no value")
                });
            }
            // A missing entry point is reported either as a dedicated error or as a contract
            // error (revert), depending on the node and the Cairo version of the account.
            Err(ProviderError::StarknetError(
                StarknetError::EntrypointNotFound | StarknetError::ContractError(_),
            )) => {}
            Err(error) => return Err(handle_rpc_error(error)),
        }
    }

    bail!(
        "Failed to read the guardian of Argent account {address:#x}: neither `get_guardian` nor `getGuardian` could be called"
    )
}

fn canonical_utf8_path(path: &Utf8Path) -> Result<Utf8PathBuf> {
    path.canonicalize_utf8()
        .with_context(|| format!("Failed to canonicalize keystore `{path}`"))
}

fn native_account_from_starkli(
    account_file: &Utf8Path,
    keystore: &Utf8Path,
    password_env: Option<String>,
) -> Result<AccountRecord> {
    let persisted_keystore =
        canonical_utf8_path(keystore).context("Failed to resolve the imported keystore path")?;
    starkli::load_account(
        account_file,
        SignerSpec::Keystore(KeystoreSpec::new(persisted_keystore, password_env)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use sncast::signers::KeystoreFile;
    use starknet_rust::core::utils::get_selector_from_name;
    use starknet_rust::signers::SigningKey;
    use tempfile::TempDir;
    use test_case::test_case;
    use wiremock::matchers::{body_partial_json, method};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    // Reuse an existing environment value as the keystore password without mutating the process
    // environment (other tests run concurrently).
    const PASSWORD_ENV: &str = "PATH";
    const ACCOUNTS_FILE_CONTENTS: &[u8] = b"{}\n";

    fn sierra_class() -> Value {
        json!({"result": {
            "sierra_program": [],
            "contract_class_version": "0.1.0",
            "entry_points_by_type": {"CONSTRUCTOR": [], "EXTERNAL": [], "L1_HANDLER": []},
            "abi": "[]"
        }})
    }

    fn legacy_class() -> Value {
        json!({"result": {
            "program": "",
            "entry_points_by_type": {"CONSTRUCTOR": [], "EXTERNAL": [], "L1_HANDLER": []},
            "abi": []
        }})
    }

    fn rpc_error() -> Value {
        json!({"error": {"code": -32603, "message": "Internal error"}})
    }

    fn contract_not_found() -> Value {
        json!({"error": {"code": 20, "message": "Contract not found"}})
    }

    fn entrypoint_not_found() -> Value {
        json!({"error": {"code": 21, "message": "Requested entrypoint does not exist in the contract"}})
    }

    fn contract_error() -> Value {
        json!({"error": {
            "code": 40,
            "message": "Contract error",
            "data": {"revert_error": "ENTRYPOINT_NOT_FOUND"}
        }})
    }

    fn public_key() -> Felt {
        SigningKey::from_secret_scalar(Felt::ONE)
            .verifying_key()
            .scalar()
    }

    async fn mock(server: &MockServer, request: Value, response: Value) {
        let mut body = json!({"jsonrpc": "2.0", "id": 1});
        body.as_object_mut()
            .unwrap()
            .extend(response.as_object().unwrap().clone());
        Mock::given(method("POST"))
            .and(body_partial_json(request))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(server)
            .await;
    }

    async fn mock_rpc(server: &MockServer, rpc_method: &str, response: Value) {
        mock(server, json!({"method": rpc_method}), response).await;
    }

    async fn mock_guardian(server: &MockServer, entry_point: &str, response: Value) {
        let selector = get_selector_from_name(entry_point).unwrap();
        let request = json!({
            "method": "starknet_call",
            "params": {"request": {"entry_point_selector": format!("{selector:#x}")}}
        });
        mock(server, request, response).await;
    }

    struct ImportRun {
        result: Result<AccountImportResponse>,
        repository: AccountRepository,
        accounts_file: Utf8PathBuf,
        _directory: TempDir,
    }

    /// Writes `account` as a starkli account file next to a keystore for [`public_key`] and
    /// imports it into a fresh accounts file.
    async fn run_import(server: &MockServer, account: &Value) -> ImportRun {
        run_import_with_accounts(server, account, ACCOUNTS_FILE_CONTENTS).await
    }

    /// Like [`run_import`], but starts from an accounts file with `accounts_file_contents`.
    async fn run_import_with_accounts(
        server: &MockServer,
        account: &Value,
        accounts_file_contents: &[u8],
    ) -> ImportRun {
        run_import_with(server, account, accounts_file_contents, PASSWORD_ENV).await
    }

    /// Like [`run_import_with_accounts`], but reads the password from `password_env`.
    async fn run_import_with(
        server: &MockServer,
        account: &Value,
        accounts_file_contents: &[u8],
        password_env: &str,
    ) -> ImportRun {
        let directory = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(directory.path().to_owned()).unwrap();
        let keystore = root.join("key.json");
        let password = std::env::var(PASSWORD_ENV).unwrap();
        KeystoreFile::create(&keystore, Felt::ONE, &password).unwrap();
        let starkli_file = root.join("starkli.json");
        std::fs::write(&starkli_file, serde_json::to_vec(account).unwrap()).unwrap();
        let accounts_file = root.join("accounts.json");
        std::fs::write(&accounts_file, accounts_file_contents).unwrap();
        let repository = AccountRepository::try_new(&accounts_file).unwrap();

        let import = ImportStarkli {
            name: Some("imported".to_owned()),
            account_file: starkli_file,
            keystore,
            keystore_password_env: Some(password_env.to_owned()),
            add_profile: None,
            rpc: RpcArgs::default(),
            silent: true,
        };
        let provider = sncast::get_provider(&server.uri().parse().unwrap()).unwrap();
        let result = import_starkli(
            &repository,
            &provider,
            &import,
            &CastConfig::default(),
            &UI::default(),
        )
        .await;

        ImportRun {
            result,
            repository,
            accounts_file,
            _directory: directory,
        }
    }

    fn imported_record(run: &ImportRun) -> AccountRecord {
        run.repository
            .find(
                &ChainId::from(Felt::ONE),
                &AccountName::new("imported").unwrap(),
            )
            .unwrap()
    }

    fn assert_failed_without_saving(run: ImportRun, expected_error: &str) {
        assert_failed_with_accounts(run, expected_error, ACCOUNTS_FILE_CONTENTS);
    }

    fn assert_failed_with_accounts(
        run: ImportRun,
        expected_error: &str,
        accounts_file_contents: &[u8],
    ) {
        let Err(error) = run.result else {
            panic!("import unexpectedly succeeded");
        };
        assert!(format!("{error:#}").contains(expected_error), "{error:#}");
        assert_eq!(
            std::fs::read(&run.accounts_file).unwrap(),
            accounts_file_contents
        );
    }

    fn open_zeppelin_account(address: Option<Value>, class_hash: Value) -> Value {
        let mut account = json!({
            "variant": {"type": "open_zeppelin", "public_key": format!("{:#x}", public_key())},
            "deployment": {"status": "deployed"}
        });
        if let Some(address) = address {
            account["deployment"]["address"] = address;
        }
        account["deployment"]["class_hash"] = class_hash;
        account
    }

    #[test_case(json!("0x456"), sierra_class(), false; "deployed")]
    #[test_case(json!("0x456"), legacy_class(), true; "legacy")]
    #[test_case(Value::Null, sierra_class(), false; "class_hash_from_network")]
    #[tokio::test]
    async fn import_starkli_saves_deployed_account(
        class_hash: Value,
        class_response: Value,
        legacy: bool,
    ) {
        let server = MockServer::start().await;
        mock_rpc(
            &server,
            "starknet_getClassHashAt",
            json!({"result": "0x456"}),
        )
        .await;
        mock_rpc(&server, "starknet_getClass", class_response).await;
        mock_rpc(&server, "starknet_chainId", json!({"result": "0x1"})).await;

        let mut account = open_zeppelin_account(Some(json!("0x123")), class_hash);
        // The network decides the deployment status and whether the class is legacy, not the file.
        account["deployment"]["status"] = json!("undeployed");
        account["variant"]["legacy"] = json!(!legacy);
        // The salt is only meaningful for deploying, so it is not stored.
        account["deployment"]["salt"] = json!("0x1");

        let run = run_import(&server, &account).await;

        run.result.as_ref().unwrap();
        let record = imported_record(&run);
        assert_eq!(record.deployed, Some(true));
        assert_eq!(record.legacy, Some(legacy));
        assert_eq!(record.salt, None);
        assert_eq!(record.address, Felt::from_hex("0x123").unwrap());
        assert_eq!(record.class_hash, Some(Felt::from_hex("0x456").unwrap()));
        let SignerSpec::Keystore(spec) = record.signer else {
            panic!("the native keystore signer was not persisted");
        };
        assert!(spec.path().is_absolute());
        assert_eq!(spec.password_env(), Some(PASSWORD_ENV));
    }

    #[test_case(
        Some(json!("0x123")), json!("0x456"), contract_not_found(), sierra_class(), json!({"result": "0x1"}),
        "Account 0x123 is not deployed. Deploy it with starkli first, or create a new account with `sncast account create`";
        "undeployed"
    )]
    #[test_case(
        None, json!("0x456"), json!({"result": "0x456"}), sierra_class(), json!({"result": "0x1"}),
        "Missing deployment.address: only deployed accounts can be imported. To import an account manually, use `sncast account import --address <ADDRESS>`";
        "missing_address"
    )]
    #[test_case(
        Some(json!(7)), json!("0x456"), json!({"result": "0x456"}), sierra_class(), json!({"result": "0x1"}),
        "Invalid felt at `/deployment/address`";
        "malformed_address"
    )]
    #[test_case(
        Some(json!("0x123")), json!("0xzz"), json!({"result": "0x456"}), sierra_class(), json!({"result": "0x1"}),
        "Invalid felt at `/deployment/class_hash`";
        "malformed_class_hash"
    )]
    #[test_case(
        Some(json!("0x123")), json!("0x789"), json!({"result": "0x456"}), sierra_class(), json!({"result": "0x1"}),
        "Incorrect class hash 0x789 for account address 0x123 was provided. The class hash of the deployed account is 0x456";
        "mismatched_class_hash"
    )]
    #[test_case(
        Some(json!("0x123")), json!("0x456"), rpc_error(), sierra_class(), json!({"result": "0x1"}),
        "Unknown RPC error";
        "class_hash_rpc_error"
    )]
    #[test_case(
        Some(json!("0x123")), json!("0x456"), json!({"result": "0x456"}), rpc_error(), json!({"result": "0x1"}),
        "Unknown RPC error";
        "class_rpc_error"
    )]
    #[test_case(
        Some(json!("0x123")), json!("0x456"), json!({"result": "0x456"}), sierra_class(), rpc_error(),
        "Failed to fetch chain_id";
        "chain_id_rpc_error"
    )]
    #[tokio::test]
    async fn import_starkli_rejects_invalid_account_before_saving(
        address: Option<Value>,
        class_hash: Value,
        class_hash_response: Value,
        class_response: Value,
        chain_id_response: Value,
        expected_error: &str,
    ) {
        let server = MockServer::start().await;
        mock_rpc(&server, "starknet_getClassHashAt", class_hash_response).await;
        mock_rpc(&server, "starknet_getClass", class_response).await;
        mock_rpc(&server, "starknet_chainId", chain_id_response).await;

        let run = run_import(&server, &open_zeppelin_account(address, class_hash)).await;

        assert_failed_without_saving(run, expected_error);
    }

    #[test_case(Some(json!({"result": ["0x0"]})), None, None; "no_guardian")]
    #[test_case(
        Some(json!({"result": ["0x5"]})), None,
        Some("Argent accounts with a guardian are not supported");
        "guardian"
    )]
    #[test_case(
        Some(entrypoint_not_found()), Some(json!({"result": ["0x0"]})), None;
        "cairo0_no_guardian"
    )]
    #[test_case(
        Some(contract_error()), Some(json!({"result": ["0x5"]})),
        Some("Argent accounts with a guardian are not supported");
        "cairo0_guardian"
    )]
    #[test_case(
        Some(contract_error()), Some(entrypoint_not_found()),
        Some("Failed to read the guardian of Argent account 0x123: neither `get_guardian` nor `getGuardian` could be called");
        "no_guardian_entry_point"
    )]
    #[test_case(
        Some(json!({"result": []})), None,
        Some("`get_guardian` of account 0x123 returned no value");
        "empty_result"
    )]
    #[test_case(Some(rpc_error()), None, Some("Unknown RPC error"); "rpc_error")]
    #[tokio::test]
    async fn import_starkli_rejects_argent_accounts_with_guardian(
        get_guardian: Option<Value>,
        get_guardian_cairo0: Option<Value>,
        expected_error: Option<&str>,
    ) {
        let server = MockServer::start().await;
        mock_rpc(
            &server,
            "starknet_getClassHashAt",
            json!({"result": "0x456"}),
        )
        .await;
        mock_rpc(&server, "starknet_getClass", sierra_class()).await;
        mock_rpc(&server, "starknet_chainId", json!({"result": "0x1"})).await;
        if let Some(response) = get_guardian {
            mock_guardian(&server, "get_guardian", response).await;
        }
        if let Some(response) = get_guardian_cairo0 {
            mock_guardian(&server, "getGuardian", response).await;
        }
        let account = json!({
            "variant": {
                "type": "argent",
                "owner": format!("{:#x}", public_key()),
                // The file is ignored: the guardian is read from the network.
                "guardian": "0x0"
            },
            "deployment": {"status": "deployed", "address": "0x123", "class_hash": "0x456"}
        });

        let run = run_import(&server, &account).await;

        if let Some(expected_error) = expected_error {
            assert_failed_without_saving(run, expected_error);
        } else {
            run.result.as_ref().unwrap();
            let record = imported_record(&run);
            assert_eq!(record.account_type, Some(AccountType::Ready));
            assert_eq!(record.deployed, Some(true));
        }
    }

    #[tokio::test]
    async fn import_starkli_rejects_taken_name_before_decrypting() {
        let server = MockServer::start().await;
        // Only the chain ID is mocked: the import must fail before any other RPC call.
        mock_rpc(&server, "starknet_chainId", json!({"result": "0x1"})).await;
        let accounts_file_contents = br#"{
            "version": 2,
            "accounts": {
                "0x1": {
                    "imported": {
                        "public_key": "0x1",
                        "address": "0x3",
                        "signer": {"type": "keystore", "path": "/keys/imported.json"}
                    }
                }
            }
        }"#;

        let run = run_import_with_accounts(
            &server,
            &open_zeppelin_account(Some(json!("0x123")), json!("0x456")),
            accounts_file_contents,
        )
        .await;

        assert_failed_with_accounts(
            run,
            "account `imported` already exists for chain ID",
            accounts_file_contents,
        );
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1, "{requests:?}");
    }

    #[test_case(
        json!({"variant": {"public_key": "0x1"}, "deployment": {"address": "0x123"}}),
        "Missing `variant.type` in account JSON file";
        "missing_variant_type"
    )]
    #[test_case(
        open_zeppelin_account(None, json!("0x456")),
        "Missing deployment.address";
        "missing_address"
    )]
    #[tokio::test]
    async fn import_starkli_rejects_invalid_account_file_before_password(
        account: Value,
        expected_error: &str,
    ) {
        let server = MockServer::start().await;

        // The password variable is unset, so reading the password would fail with another error.
        let run = run_import_with(
            &server,
            &account,
            ACCOUNTS_FILE_CONTENTS,
            "SNCAST_IMPORT_STARKLI_UNSET_PASSWORD",
        )
        .await;

        assert_failed_without_saving(run, expected_error);
        let requests = server.received_requests().await.unwrap();
        assert!(requests.is_empty(), "{requests:?}");
    }
}
