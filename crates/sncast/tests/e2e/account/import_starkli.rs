use crate::helpers::constants::{DEVNET_OZ_CLASS_HASH_CAIRO_1, URL};
use crate::helpers::runner::runner;
use camino::Utf8PathBuf;
use configuration::CONFIG_FILENAME;
use configuration::test_utils::copy_config_to_tempdir;
use indoc::{formatdoc, indoc};
use serde_json::json;
use shared::test_utils::output_assert::assert_stderr_contains;
use sncast::signers::KeystoreFile;
use starknet_types_core::felt::Felt;
use std::fs;
use tempfile::{TempDir, tempdir};

// Devnet predeployed account `oz_cairo_1` from `tests/data/accounts/accounts.json`.
const ADDRESS: &str = "0x691a61b12a7105b1372cc377f135213c11e8400a546f6b0e7ea0296046690ce";
const PUBLIC_KEY: &str = "0x8cdbe26bc82084b04eccb3c6f8a76f12ad6c4015b3dc8ab90dc840d42cac29";
const PRIVATE_KEY: &str = "0x88ecc06581d81c76cef06d6f4f0c1b28";

const PASSWORD_ENV: &str = "STARKLI_KEYSTORE_PASSWORD";
const PASSWORD: &str = "secret";

/// Writes a starkli account file (`account.json`) and keystore (`keystore.json`) to `directory`.
fn write_starkli_files(directory: &TempDir, address: &str) {
    let account = json!({
        "version": 1,
        "variant": {"type": "open_zeppelin", "version": 1, "public_key": PUBLIC_KEY, "legacy": false},
        "deployment": {"status": "deployed", "class_hash": format!("{DEVNET_OZ_CLASS_HASH_CAIRO_1:#x}"), "address": address}
    });
    fs::write(
        directory.path().join("account.json"),
        serde_json::to_vec_pretty(&account).unwrap(),
    )
    .unwrap();
    let keystore = Utf8PathBuf::from_path_buf(directory.path().join("keystore.json")).unwrap();
    KeystoreFile::create(&keystore, Felt::from_hex(PRIVATE_KEY).unwrap(), PASSWORD).unwrap();
}

fn import_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "--accounts-file",
        "accounts.json",
        "account",
        "import-starkli",
        "--url",
        URL,
        "--name",
        "my_starkli_account",
        "--account-file",
        "account.json",
        "--keystore",
        "keystore.json",
        "--keystore-password-env",
        PASSWORD_ENV,
        "--silent",
    ];
    args.extend_from_slice(extra);
    args
}

#[tokio::test]
pub async fn test_happy_case_add_profile() {
    let tempdir = tempdir().unwrap();
    write_starkli_files(&tempdir, ADDRESS);

    let output = runner(&import_args(&["--add-profile", "my_starkli_account"]))
        .current_dir(tempdir.path())
        .env(PASSWORD_ENV, PASSWORD)
        .stdin("")
        .assert()
        .success();

    let config_path = Utf8PathBuf::from_path_buf(tempdir.path().join(CONFIG_FILENAME))
        .unwrap()
        .canonicalize_utf8()
        .unwrap();
    output.stdout_eq(formatdoc! {r"
        Success: Account imported successfully

        Account Name: my_starkli_account
        Add Profile:  Profile my_starkli_account successfully added to {config_path}
    "});

    let accounts: serde_json::Value =
        serde_json::from_slice(&fs::read(tempdir.path().join("accounts.json")).unwrap()).unwrap();
    let account = &accounts["accounts"]["SN_SEPOLIA"]["my_starkli_account"];
    let keystore = tempdir.path().join("keystore.json").canonicalize().unwrap();
    assert_eq!(
        account,
        &json!({
            "public_key": PUBLIC_KEY,
            "address": ADDRESS,
            "deployed": true,
            "class_hash": format!("{DEVNET_OZ_CLASS_HASH_CAIRO_1:#x}"),
            "legacy": false,
            "type": "open_zeppelin",
            "signer": {
                "type": "keystore",
                "path": keystore.to_str().unwrap(),
                "password_env": PASSWORD_ENV
            }
        })
    );

    let config = fs::read_to_string(&config_path).unwrap();
    assert!(
        config.contains("[sncast.my_starkli_account]")
            && config.contains("account = \"my_starkli_account\""),
        "{config}"
    );
}

#[tokio::test]
pub async fn test_undeployed_account() {
    let tempdir = tempdir().unwrap();
    write_starkli_files(&tempdir, "0x202");

    let output = runner(&import_args(&[]))
        .current_dir(tempdir.path())
        .env(PASSWORD_ENV, PASSWORD)
        .stdin("")
        .assert()
        .failure();

    assert_stderr_contains(
        output,
        indoc! {r"
        Command: account import-starkli
        Error: Account 0x202 is not deployed. Deploy it with starkli first, or create a new account with `sncast account create`
        "},
    );
    assert!(!tempdir.path().join("accounts.json").exists());
}

#[tokio::test]
pub async fn test_profile_already_exists() {
    let tempdir = copy_config_to_tempdir("tests/data/files/snfoundry_correct.toml", None);
    write_starkli_files(&tempdir, ADDRESS);
    let config_path = tempdir.path().join(CONFIG_FILENAME);
    let config_before = fs::read(&config_path).unwrap();

    // The password variable is unset, so reading the password would fail with a different error.
    let output = runner(&import_args(&["--add-profile", "default"]))
        .current_dir(tempdir.path())
        .env_remove(PASSWORD_ENV)
        .env_remove("SNCAST_KEYSTORE_PASSWORD")
        .stdin("")
        .assert()
        .failure();

    assert_stderr_contains(
        output,
        indoc! {r"
        Command: account import-starkli
        Error: Failed to add profile = default to the snfoundry.toml. Profile already exists
        "},
    );
    assert!(!tempdir.path().join("accounts.json").exists());
    assert_eq!(fs::read(&config_path).unwrap(), config_before);
}
