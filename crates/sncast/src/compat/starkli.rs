use anyhow::{Context, Result, bail, ensure};
use camino::Utf8Path;
use serde_json::Value;
use starknet_rust::signers::SigningKey;
use starknet_types_core::felt::Felt;

use crate::accounts::{AccountRecord, AccountType};
use crate::signers::{KeystoreFile, SignerSpec};

/// Loads a starkli account file as a native [`AccountRecord`] with the given `signer`.
///
/// The keystore is not accessed: use [`verify_keystore`] to check that it matches the account.
///
/// Only deployed accounts are supported: the address is read from `deployment.address` and is
/// never derived from the account metadata. The import command resolves the class hash and the
/// deployment state from the network.
pub fn load_account(account_path: &Utf8Path, signer: SignerSpec) -> Result<AccountRecord> {
    if !account_path.exists() {
        bail!("Account file = {account_path} does not exist");
    }

    let account_info = read_json_file(account_path)?;

    let account_type = match string_value(&account_info, "/variant/type")
        .context("Missing `variant.type` in account JSON file")?
    {
        "argent" => AccountType::Ready,
        other => other.parse()?,
    };

    let public_key = match account_type {
        AccountType::Ready => {
            // Starkli renamed `signer` to `owner`, retaining it as a serde alias.
            // Like serde, reject both fields even if their values are identical.
            match (
                account_info.pointer("/variant/owner"),
                account_info.pointer("/variant/signer"),
            ) {
                (Some(_), Some(_)) => bail!("duplicate field `owner` in starkli account variant"),
                (Some(owner), None) => felt_value(owner, "/variant/owner")?,
                (None, Some(signer)) => felt_value(signer, "/variant/signer")?,
                (None, None) => None,
            }
        }
        AccountType::OpenZeppelin => optional_felt(&account_info, "/variant/public_key")?,
        AccountType::Braavos => braavos_public_key(&account_info)?,
    }
    .context("Failed to get public key from account JSON file")?;

    let address = optional_felt(&account_info, "/deployment/address")?.context(
        "Missing deployment.address: only deployed accounts can be imported. To import an account manually, use `sncast account import --address <ADDRESS>`",
    )?;
    let class_hash = optional_felt(&account_info, "/deployment/class_hash")?;

    Ok(AccountRecord {
        public_key,
        address,
        salt: None,
        deployed: None,
        class_hash,
        legacy: None,
        account_type: Some(account_type),
        signer,
    })
}

fn optional_felt(json: &Value, pointer: &str) -> Result<Option<Felt>> {
    json.pointer(pointer)
        .map_or(Ok(None), |value| felt_value(value, pointer))
}

/// Parses a hex felt string found at `pointer`; `null` is treated as absent.
fn felt_value(value: &Value, pointer: &str) -> Result<Option<Felt>> {
    if value.is_null() {
        return Ok(None);
    }
    value
        .as_str()
        .and_then(|value| Felt::from_hex(value).ok())
        .map(Some)
        .with_context(|| format!("Invalid felt at `{pointer}` in account JSON file"))
}

/// Decrypts the starkli keystore and checks that its private key matches `public_key`.
///
/// The decrypted key never leaves this function.
pub fn verify_keystore(keystore_path: &Utf8Path, password: &str, public_key: Felt) -> Result<()> {
    if !keystore_path.exists() {
        bail!("Keystore file = {keystore_path} does not exist");
    }

    let private_key = KeystoreFile::decrypt(keystore_path, password)?.secret_scalar();
    let derived_public_key = SigningKey::from_secret_scalar(private_key)
        .verifying_key()
        .scalar();
    ensure!(
        derived_public_key == public_key,
        "Public key and private key from keystore do not match"
    );

    Ok(())
}

fn braavos_public_key(account_info: &Value) -> Result<Option<Felt>> {
    match string_value(account_info, "/variant/multisig/status") {
        Some("off") => {}
        Some("on") => bail!("Braavos accounts cannot be imported with multisig on"),
        _ => {
            bail!("Braavos accounts can only be imported with an explicit multisig status of 'off'")
        }
    }

    account_info
        .pointer("/variant/signers")
        .and_then(Value::as_array)
        .filter(|signers| signers.len() == 1)
        .context("Braavos accounts can only be imported with one seed signer")?;

    ensure!(
        string_value(account_info, "/variant/signers/0/type") == Some("stark"),
        "Braavos accounts can only be imported with a Stark seed signer"
    );

    optional_felt(account_info, "/variant/signers/0/public_key")
}

fn string_value<'a>(json: &'a Value, pointer: &str) -> Option<&'a str> {
    json.pointer(pointer).and_then(Value::as_str)
}

fn read_json_file(path: &Utf8Path) -> Result<Value> {
    let contents =
        std::fs::read_to_string(path).with_context(|| format!("Failed to read a file = {path}"))?;
    serde_json::from_str(&contents)
        .with_context(|| format!("Failed to parse account file '{path}'"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signers::KeystoreSpec;
    use camino::Utf8PathBuf;
    use serde_json::json;
    use test_case::test_case;

    fn fixtures() -> Utf8PathBuf {
        Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/keystore")
    }

    fn read_fixture(name: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(fixtures().join(name)).unwrap()).unwrap()
    }

    fn signer() -> SignerSpec {
        SignerSpec::Keystore(KeystoreSpec::new(fixtures().join("my_key.json"), None))
    }

    fn load(account: &Value) -> Result<AccountRecord> {
        let directory = tempfile::tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(directory.path().join("account.json")).unwrap();
        std::fs::write(&path, serde_json::to_vec(account).unwrap()).unwrap();
        load_account(&path, signer())
    }

    fn verify(account: &AccountRecord) -> Result<()> {
        verify_keystore(&fixtures().join("my_key.json"), "123", account.public_key)
    }

    #[test_case("owner"; "owner")]
    #[test_case("signer"; "legacy_signer")]
    fn argent_import_accepts_owner_alias(field: &str) {
        let mut account = read_fixture("my_account_argent.json");
        let owner = account["variant"]
            .as_object_mut()
            .unwrap()
            .remove("owner")
            .unwrap();
        account["variant"][field] = owner.clone();

        let account = load(&account).unwrap();

        assert_eq!(account.account_type, Some(AccountType::Ready));
        assert_eq!(
            account.public_key,
            Felt::from_hex(owner.as_str().unwrap()).unwrap()
        );
        verify(&account).unwrap();
    }

    #[test_case(json!({"owner": "0x1", "signer": "0x1"}), "duplicate field `owner`"; "identical_aliases")]
    #[test_case(json!({"owner": "0x1", "signer": "0x2"}), "duplicate field `owner`"; "conflicting_aliases")]
    #[test_case(json!({"signer": "invalid"}), "Invalid felt at `/variant/signer`"; "malformed_alias")]
    fn argent_import_rejects_ambiguous_or_malformed_owner(mut variant: Value, error: &str) {
        variant["type"] = json!("argent");
        let account = json!({
            "variant": variant,
            "deployment": {"address": "0x123", "status": "deployed"}
        });

        let result = load(&account);

        assert!(result.unwrap_err().to_string().contains(error));
    }

    #[test]
    fn felts_are_parsed_as_hex_with_or_without_prefix() {
        let json = json!({"prefixed": "0x10", "unprefixed": "10", "null": null, "number": 16});

        assert_eq!(
            optional_felt(&json, "/prefixed").unwrap(),
            Some(Felt::from(16))
        );
        assert_eq!(
            optional_felt(&json, "/unprefixed").unwrap(),
            Some(Felt::from(16))
        );
        assert_eq!(optional_felt(&json, "/null").unwrap(), None);
        assert_eq!(optional_felt(&json, "/missing").unwrap(), None);
        assert!(
            optional_felt(&json, "/number")
                .unwrap_err()
                .to_string()
                .contains("Invalid felt at `/number`")
        );
    }

    #[test]
    fn unprefixed_public_key_in_account_file_is_parsed_as_hex() {
        let mut account = read_fixture("my_account_argent.json");
        let owner = account["variant"]["owner"].as_str().unwrap().to_owned();
        account["variant"]["owner"] = json!(owner.trim_start_matches("0x"));

        let account = load(&account).unwrap();

        assert_eq!(account.public_key, Felt::from_hex(&owner).unwrap());
        verify(&account).unwrap();
    }

    #[test_case(json!("off"), None; "off")]
    #[test_case(json!("on"), Some("cannot be imported with multisig on"); "on")]
    #[test_case(json!("unknown"), Some("explicit multisig status of 'off'"); "unknown")]
    fn braavos_import_requires_explicit_multisig_off(status: Value, error: Option<&str>) {
        let mut account = read_fixture("my_account_braavos_invalid_multisig.json");
        account["variant"]["multisig"]["status"] = status;

        let result = load(&account);

        if let Some(error) = error {
            assert!(result.unwrap_err().to_string().contains(error));
        } else {
            let account = result.unwrap();
            assert_eq!(account.account_type, Some(AccountType::Braavos));
            verify(&account).unwrap();
        }
    }

    #[test]
    fn braavos_import_rejects_multiple_signers() {
        let error = load(&read_fixture("my_account_braavos_multiple_signers.json")).unwrap_err();
        assert_eq!(
            error.to_string(),
            "Braavos accounts can only be imported with one seed signer"
        );
    }

    #[test]
    fn starkli_conversion_rejects_wrong_password_and_mismatched_key() {
        let account = load_account(&fixtures().join("my_account.json"), signer()).unwrap();

        let error = verify_keystore(
            &fixtures().join("my_key.json"),
            "wrong password",
            account.public_key,
        )
        .unwrap_err();
        assert!(error.to_string().contains("decrypt"));

        assert_eq!(
            verify_keystore(
                &fixtures().join("predeployed_key.json"),
                "123",
                account.public_key,
            )
            .unwrap_err()
            .to_string(),
            "Public key and private key from keystore do not match"
        );
    }

    #[test]
    fn load_account_keeps_given_signer() {
        let account = load_account(&fixtures().join("my_account.json"), signer()).unwrap();
        let SignerSpec::Keystore(spec) = account.signer else {
            panic!("the given keystore signer was not kept");
        };
        assert_eq!(spec.path(), fixtures().join("my_key.json"));
    }
}
