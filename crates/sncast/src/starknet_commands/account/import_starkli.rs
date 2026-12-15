use crate::starknet_commands::account::{
    generate_add_profile_message, profile_exists, save_account,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use camino::Utf8PathBuf;
use clap::Args;
use configuration::resolve_config_file;
use foundry_ui::UI;
use sncast::accounts::{AccountRecord, AccountRepository, AccountType};
use sncast::compat::starkli;
use sncast::helpers::configuration::CastConfig;
use sncast::helpers::rpc::RpcArgs;
use sncast::response::account::import::AccountImportResponse;
use sncast::signers::{KeystoreSpec, SignerSpec, keystore_password, parse_password_env_name};
use sncast::{check_if_legacy_contract, get_chain_id, handle_rpc_error};
use starknet_rust::core::types::{BlockId, BlockTag, FunctionCall, StarknetError};
use starknet_rust::core::utils::get_selector_from_name;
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

    let password = keystore_password(&credential_spec)?;

    let mut account = native_account_from_starkli(
        &import.account_file,
        &import.keystore,
        &password,
        import.keystore_password_env.clone(),
    )?;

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

    let chain_id = get_chain_id(provider).await?;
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
    for entry_point in ["get_guardian", "getGuardian"] {
        let call = FunctionCall {
            contract_address: address,
            entry_point_selector: get_selector_from_name(entry_point)
                .expect("Failed to get selector"),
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

fn canonical_utf8_path(path: &Utf8PathBuf) -> Result<Utf8PathBuf> {
    let canonical = std::fs::canonicalize(path)
        .with_context(|| format!("Failed to canonicalize keystore `{path}`"))?;

    Utf8PathBuf::from_path_buf(canonical)
        .map_err(|path| anyhow!("Keystore path is not valid UTF-8: {}", path.display()))
}

fn native_account_from_starkli(
    account_file: &Utf8PathBuf,
    keystore: &Utf8PathBuf,
    password: &str,
    password_env: Option<String>,
) -> Result<AccountRecord> {
    let mut account = starkli::load_account_with_password(account_file, keystore, password)?;
    starkli::verify_private_key(&account)?;
    let persisted_keystore =
        canonical_utf8_path(keystore).context("Failed to resolve the imported keystore path")?;
    account.signer = SignerSpec::Keystore(KeystoreSpec::new(persisted_keystore, password_env));
    Ok(account)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use sncast::accounts::{AccountName, ChainId};
    use sncast::signers::KeystoreFile;
    use starknet_rust::signers::SigningKey;
    use wiremock::matchers::{body_partial_json, method};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn canonicalizes_relative_keystore_path_for_native_storage() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("key.json");
        std::fs::write(&path, "{}").unwrap();
        let path = Utf8PathBuf::from_path_buf(path).unwrap();

        let canonical = canonical_utf8_path(&path).unwrap();

        assert!(canonical.is_absolute());
        assert!(canonical.ends_with("key.json"));
    }

    #[test]
    fn converts_starkli_pair_to_native_keystore_signer() {
        let fixtures = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/keystore");

        let account = native_account_from_starkli(
            &fixtures.join("my_account.json"),
            &fixtures.join("my_key.json"),
            "123",
            Some("ALICE_KEYSTORE_PASSWORD".to_owned()),
        )
        .unwrap();

        let SignerSpec::Keystore(spec) = account.signer else {
            panic!("expected a native keystore signer");
        };
        assert!(spec.path().is_absolute());
        assert_eq!(spec.password_env(), Some("ALICE_KEYSTORE_PASSWORD"));
    }

    #[tokio::test]
    async fn duplicate_profile_is_rejected_before_credentials_or_mutation() {
        const CHILD_ENV: &str = "SNCAST_TEST_STARKLI_DUPLICATE_PROFILE_CHILD";
        const PASSWORD_ENV: &str = "SNCAST_TEST_STARKLI_UNSET_PASSWORD";
        if std::env::var_os(CHILD_ENV).is_none() {
            // Config resolution uses cwd. Isolate it in a child test process rather than
            // changing the working directory shared by concurrently running tests.
            let directory = tempfile::tempdir().unwrap();
            let test_name = concat!(
                module_path!(),
                "::duplicate_profile_is_rejected_before_credentials_or_mutation"
            );
            // The test harness omits the crate name included by module_path!().
            let (_, test_name) = test_name.split_once("::").unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", test_name, "--nocapture"])
                .env(CHILD_ENV, "1")
                .env_remove(PASSWORD_ENV)
                .env_remove("SNCAST_KEYSTORE_PASSWORD")
                .current_dir(directory.path())
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "child test failed: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
            return;
        }

        let root = Utf8PathBuf::try_from(std::env::current_dir().unwrap()).unwrap();
        let config_path = root.join("snfoundry.toml");
        let config_bytes = b"[sncast.existing]\naccount = \"alice\"\n";
        std::fs::write(&config_path, config_bytes).unwrap();
        let fixtures = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/keystore");
        let keystore = root.join("key.json");
        let keystore_bytes = std::fs::read(fixtures.join("my_key.json")).unwrap();
        std::fs::write(&keystore, &keystore_bytes).unwrap();
        let starkli_file = root.join("starkli.json");
        let source_bytes = std::fs::read(fixtures.join("my_account_argent.json")).unwrap();
        std::fs::write(&starkli_file, &source_bytes).unwrap();
        let import = ImportStarkli {
            name: None,
            account_file: starkli_file.clone(),
            keystore: keystore.clone(),
            // An unset explicit password variable must not be consulted before preflight.
            keystore_password_env: Some(PASSWORD_ENV.to_owned()),
            add_profile: Some("existing".to_owned()),
            rpc: RpcArgs::default(),
            silent: true,
        };
        let provider = sncast::get_provider(&"http://127.0.0.1:1".parse().unwrap()).unwrap();

        for existing_file in [true, false] {
            let accounts_file = root.join(if existing_file {
                "accounts.json"
            } else {
                "absent.json"
            });
            let accounts_bytes = b"{}\n";
            if existing_file {
                std::fs::write(&accounts_file, accounts_bytes).unwrap();
            }
            let repository = AccountRepository::try_new(&accounts_file).unwrap();

            let error = import_starkli(
                &repository,
                &provider,
                &import,
                &CastConfig::default(),
                &UI::default(),
            )
            .await
            .err()
            .expect("duplicate profile should be rejected");

            assert!(
                error.to_string().contains("Profile already exists"),
                "{error:#}"
            );
            if existing_file {
                assert_eq!(std::fs::read(&accounts_file).unwrap(), accounts_bytes);
            } else {
                assert!(!accounts_file.exists());
            }
            assert_eq!(std::fs::read(&config_path).unwrap(), config_bytes);
            assert_eq!(std::fs::read(&keystore).unwrap(), keystore_bytes);
            assert_eq!(std::fs::read(&starkli_file).unwrap(), source_bytes);
        }
    }

    async fn mock_rpc(server: &MockServer, rpc_method: &str, response: Value) {
        let mut body = json!({"jsonrpc": "2.0", "id": 1});
        body.as_object_mut()
            .unwrap()
            .extend(response.as_object().unwrap().clone());
        Mock::given(method("POST"))
            .and(body_partial_json(json!({"method": rpc_method})))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(server)
            .await;
    }

    #[tokio::test]
    #[expect(clippy::too_many_lines)]
    async fn import_starkli_validates_metadata_before_saving() {
        let directory = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(directory.path().to_owned()).unwrap();
        let keystore = root.join("key.json");
        // Reuse an existing environment value as a test password without mutating the process
        // environment (other tests run concurrently).
        let password = std::env::var("PATH").unwrap();
        KeystoreFile::create(&keystore, Felt::ONE, &password).unwrap();
        let public_key = SigningKey::from_secret_scalar(Felt::ONE)
            .verifying_key()
            .scalar();
        let sierra_class = json!({"result": {
            "sierra_program": [],
            "contract_class_version": "0.1.0",
            "entry_points_by_type": {"CONSTRUCTOR": [], "EXTERNAL": [], "L1_HANDLER": []},
            "abi": "[]"
        }});
        let missing_address = json!({"error": {"code": 20, "message": "Contract not found"}});
        let rpc_error = json!({"error": {"code": -32603, "message": "Internal error"}});

        let legacy_class = json!({"result": {
            "program": "",
            "entry_points_by_type": {"CONSTRUCTOR": [], "EXTERNAL": [], "L1_HANDLER": []},
            "abi": []
        }});

        for (case, class_hash, address_response, class_response, expected_error) in [
            (
                "legacy",
                Some("0x456"),
                json!({"result": "0x456"}),
                legacy_class.clone(),
                None,
            ),
            (
                // Cairo 0 proxy accounts are deployed accounts like any other.
                "legacy_proxy",
                Some("0x456"),
                json!({"result": "0x456"}),
                legacy_class,
                None,
            ),
            (
                "deployed",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                None,
            ),
            (
                // The deployment status in the file is ignored in favor of the network.
                "deployed_with_undeployed_status",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                None,
            ),
            (
                // The salt is only meaningful for deploying, so it is not stored.
                "salt_not_stored",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                None,
            ),
            (
                "recover_hash",
                None,
                json!({"result": "0x456"}),
                sierra_class.clone(),
                None,
            ),
            (
                "undeployed",
                Some("0x456"),
                missing_address.clone(),
                sierra_class.clone(),
                Some(
                    "Account 0x123 is not deployed. Deploy it with starkli first, or create a new account with `sncast account create`",
                ),
            ),
            (
                "undeployed_without_hash",
                None,
                missing_address,
                sierra_class.clone(),
                Some("is not deployed"),
            ),
            (
                "missing_address",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                Some(
                    "Missing deployment.address: only deployed accounts can be imported. To import an account manually, use `sncast account import --address <ADDRESS>`",
                ),
            ),
            (
                "malformed_address",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                Some("Invalid felt at `/deployment/address`"),
            ),
            (
                "malformed_class_hash",
                Some("0xzz"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                Some("Invalid felt at `/deployment/class_hash`"),
            ),
            (
                "mismatched_hash",
                Some("0x789"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                Some(
                    "Incorrect class hash 0x789 for account address 0x123 was provided. The class hash of the deployed account is 0x456",
                ),
            ),
            (
                "address_rpc_error",
                Some("0x456"),
                rpc_error.clone(),
                sierra_class.clone(),
                Some("Unknown RPC error"),
            ),
            (
                "chain_rpc_error",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                Some("Failed to fetch chain_id"),
            ),
            (
                "legacy_rpc_error",
                Some("0x456"),
                json!({"result": "0x456"}),
                rpc_error.clone(),
                Some("Unknown RPC error"),
            ),
            (
                "wrong_key",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class.clone(),
                Some("Public key and private key from keystore do not match"),
            ),
            (
                "wrong_password",
                Some("0x456"),
                json!({"result": "0x456"}),
                sierra_class,
                Some("decrypt"),
            ),
        ] {
            let server = MockServer::start().await;
            mock_rpc(&server, "starknet_getClassHashAt", address_response).await;
            mock_rpc(&server, "starknet_getClass", class_response).await;
            mock_rpc(
                &server,
                "starknet_chainId",
                if case == "chain_rpc_error" {
                    rpc_error.clone()
                } else {
                    json!({"result": "0x1"})
                },
            )
            .await;
            let provider = sncast::get_provider(&server.uri().parse().unwrap()).unwrap();
            let case_root = root.join(case);
            std::fs::create_dir(&case_root).unwrap();
            let accounts_file = case_root.join("accounts.json");
            let original = b"{}\n";
            std::fs::write(&accounts_file, original).unwrap();
            let repository = AccountRepository::try_new(&accounts_file).unwrap();
            let starkli_file = case_root.join("starkli.json");
            let mut account = json!({
                "variant": {
                    "type": "open_zeppelin", "public_key": format!("{public_key:#x}"),
                    // The network decides whether the class is legacy, not the file.
                    "legacy": !case.starts_with("legacy")
                },
                "deployment": {
                    "address": "0x123", "class_hash": class_hash,
                    "status": if case == "undeployed" { "deployed" } else { "undeployed" }
                }
            });
            match case {
                "legacy_proxy" => {
                    account["variant"]["implementation"] = json!("0x1");
                }
                "salt_not_stored" => account["deployment"]["salt"] = json!("0x1"),
                "missing_address" => {
                    account["deployment"]
                        .as_object_mut()
                        .unwrap()
                        .remove("address");
                }
                "malformed_address" => account["deployment"]["address"] = json!(7),
                "wrong_key" => account["variant"]["public_key"] = json!("0x2"),
                _ => {}
            }
            std::fs::write(&starkli_file, serde_json::to_vec(&account).unwrap()).unwrap();
            let import = ImportStarkli {
                name: Some("imported".to_owned()),
                account_file: starkli_file,
                keystore: if case == "wrong_password" {
                    assert_ne!(password, "123");
                    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/data/keystore/my_key.json")
                } else {
                    keystore.clone()
                },
                keystore_password_env: Some("PATH".to_owned()),
                add_profile: None,
                rpc: RpcArgs::default(),
                silent: true,
            };

            let result = import_starkli(
                &repository,
                &provider,
                &import,
                &CastConfig::default(),
                &UI::default(),
            )
            .await;

            if let Some(expected_error) = expected_error {
                let error = result
                    .err()
                    .unwrap_or_else(|| panic!("{case} unexpectedly succeeded"));
                assert!(
                    format!("{error:#}").contains(expected_error),
                    "{case}: {error:#}"
                );
                assert_eq!(std::fs::read(&accounts_file).unwrap(), original, "{case}");

                let absent_file = case_root.join("absent.json");
                let absent_repository = AccountRepository::try_new(&absent_file).unwrap();
                let result = import_starkli(
                    &absent_repository,
                    &provider,
                    &import,
                    &CastConfig::default(),
                    &UI::default(),
                )
                .await;
                assert!(
                    result.is_err(),
                    "{case} unexpectedly succeeded for a missing repository"
                );
                assert!(!absent_file.exists(), "{case} created an accounts file");
            } else {
                result.unwrap_or_else(|error| panic!("{case}: {error:#}"));
                let record = repository
                    .find(
                        &ChainId::from(Felt::ONE),
                        &AccountName::new("imported").unwrap(),
                    )
                    .unwrap();
                assert_eq!(record.deployed, Some(true), "{case}");
                assert_eq!(record.legacy, Some(case.starts_with("legacy")), "{case}");
                assert_eq!(record.salt, None, "{case}");
                assert_eq!(record.address, Felt::from_hex("0x123").unwrap(), "{case}");
                assert_eq!(
                    record.class_hash,
                    Some(Felt::from_hex("0x456").unwrap()),
                    "{case}"
                );
                let SignerSpec::Keystore(spec) = record.signer else {
                    panic!("{case} did not persist the native keystore signer");
                };
                assert!(spec.path().is_absolute());
                assert_eq!(spec.password_env(), Some("PATH"));
            }
        }
    }

    async fn mock_guardian(server: &MockServer, entry_point: &str, response: Value) {
        let selector = get_selector_from_name(entry_point).unwrap();
        let mut body = json!({"jsonrpc": "2.0", "id": 1});
        body.as_object_mut()
            .unwrap()
            .extend(response.as_object().unwrap().clone());
        Mock::given(method("POST"))
            .and(body_partial_json(json!({
                "method": "starknet_call",
                "params": {"request": {"entry_point_selector": format!("{selector:#x}")}}
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(server)
            .await;
    }

    #[tokio::test]
    #[expect(clippy::too_many_lines)]
    async fn import_starkli_rejects_argent_accounts_with_guardian() {
        let directory = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(directory.path().to_owned()).unwrap();
        let keystore = root.join("key.json");
        // Reuse an existing environment value as a test password without mutating the process
        // environment (other tests run concurrently).
        let password = std::env::var("PATH").unwrap();
        KeystoreFile::create(&keystore, Felt::ONE, &password).unwrap();
        let public_key = SigningKey::from_secret_scalar(Felt::ONE)
            .verifying_key()
            .scalar();
        let sierra_class = json!({"result": {
            "sierra_program": [],
            "contract_class_version": "0.1.0",
            "entry_points_by_type": {"CONSTRUCTOR": [], "EXTERNAL": [], "L1_HANDLER": []},
            "abi": "[]"
        }});
        let entrypoint_not_found = json!({"error": {"code": 21, "message": "Requested entrypoint does not exist in the contract"}});
        let contract_error = json!({"error": {
            "code": 40,
            "message": "Contract error",
            "data": {"revert_error": "ENTRYPOINT_NOT_FOUND"}
        }});
        let rpc_error = json!({"error": {"code": -32603, "message": "Internal error"}});

        // (case, `get_guardian` response, `getGuardian` response, expected error)
        for (case, get_guardian, get_guardian_cairo0, expected_error) in [
            ("no_guardian", Some(json!({"result": ["0x0"]})), None, None),
            (
                "guardian",
                Some(json!({"result": ["0x5"]})),
                None,
                Some("Argent accounts with a guardian are not supported"),
            ),
            (
                "cairo0_no_guardian",
                Some(entrypoint_not_found.clone()),
                Some(json!({"result": ["0x0"]})),
                None,
            ),
            (
                "cairo0_guardian",
                Some(contract_error.clone()),
                Some(json!({"result": ["0x5"]})),
                Some("Argent accounts with a guardian are not supported"),
            ),
            (
                "no_guardian_entry_point",
                Some(contract_error),
                Some(entrypoint_not_found),
                Some(
                    "Failed to read the guardian of Argent account 0x123: neither `get_guardian` nor `getGuardian` could be called",
                ),
            ),
            (
                "empty_result",
                Some(json!({"result": []})),
                None,
                Some("`get_guardian` of account 0x123 returned no value"),
            ),
            (
                "rpc_error",
                Some(rpc_error),
                None,
                Some("Unknown RPC error"),
            ),
        ] {
            let server = MockServer::start().await;
            mock_rpc(
                &server,
                "starknet_getClassHashAt",
                json!({"result": "0x456"}),
            )
            .await;
            mock_rpc(&server, "starknet_getClass", sierra_class.clone()).await;
            mock_rpc(&server, "starknet_chainId", json!({"result": "0x1"})).await;
            if let Some(response) = get_guardian {
                mock_guardian(&server, "get_guardian", response).await;
            }
            if let Some(response) = get_guardian_cairo0 {
                mock_guardian(&server, "getGuardian", response).await;
            }
            let provider = sncast::get_provider(&server.uri().parse().unwrap()).unwrap();
            let case_root = root.join(case);
            std::fs::create_dir(&case_root).unwrap();
            let accounts_file = case_root.join("accounts.json");
            let original = b"{}\n";
            std::fs::write(&accounts_file, original).unwrap();
            let repository = AccountRepository::try_new(&accounts_file).unwrap();
            let starkli_file = case_root.join("starkli.json");
            let account = json!({
                "variant": {
                    "type": "argent",
                    "owner": format!("{public_key:#x}"),
                    // The file is ignored: the guardian is read from the network.
                    "guardian": "0x0"
                },
                "deployment": {"status": "deployed", "address": "0x123", "class_hash": "0x456"}
            });
            std::fs::write(&starkli_file, serde_json::to_vec(&account).unwrap()).unwrap();
            let import = ImportStarkli {
                name: Some("imported".to_owned()),
                account_file: starkli_file,
                keystore: keystore.clone(),
                keystore_password_env: Some("PATH".to_owned()),
                add_profile: None,
                rpc: RpcArgs::default(),
                silent: true,
            };

            let result = import_starkli(
                &repository,
                &provider,
                &import,
                &CastConfig::default(),
                &UI::default(),
            )
            .await;

            if let Some(expected_error) = expected_error {
                let error = result
                    .err()
                    .unwrap_or_else(|| panic!("{case} unexpectedly succeeded"));
                assert!(
                    format!("{error:#}").contains(expected_error),
                    "{case}: {error:#}"
                );
                assert_eq!(std::fs::read(&accounts_file).unwrap(), original, "{case}");
            } else {
                result.unwrap_or_else(|error| panic!("{case}: {error:#}"));
                let record = repository
                    .find(
                        &ChainId::from(Felt::ONE),
                        &AccountName::new("imported").unwrap(),
                    )
                    .unwrap();
                assert_eq!(record.account_type, Some(AccountType::Ready), "{case}");
                assert_eq!(record.deployed, Some(true), "{case}");
            }
        }
    }
}
