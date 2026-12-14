use crate::helpers::constants::{
    ACCOUNT_FILE_PATH, DEVNET_OZ_CLASS_HASH_CAIRO_0, DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS, URL,
};
use crate::helpers::insta::set_snapshot_suffix;
use crate::helpers::runner::runner;
use camino::Utf8PathBuf;
use configuration::CONFIG_FILENAME;
use configuration::test_utils::copy_config_to_tempdir;
use indoc::{formatdoc, indoc};
use shared::test_utils::output_assert::{assert_stderr_contains, assert_stdout_contains};
use std::fs::{self, File};
use tempfile::tempdir;
use test_case::test_case;

#[test_case("oz"; "open_zeppelin")]
#[test_case("ready"; "ready")]
#[test_case("braavos"; "braavos")]
#[tokio::test]
pub async fn test_happy_case(input_account_type: &str) {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key",
        "0x456",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        input_account_type,
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stdout_eq(indoc! {r"
        Success: Account imported successfully

        Account Name: my_account_import
    "});

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    set_snapshot_suffix!("{input_account_type}");
    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_existent_account_address() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS,
        "--private-key",
        "0x456",
        "--type",
        "oz",
    ];

    let _ = runner(&args).current_dir(tempdir.path()).assert();

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_existent_account_address_and_incorrect_class_hash() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS,
        "--private-key",
        "0x456",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stderr_eq(formatdoc! {r"
        Command: account import
        Error: Incorrect class hash {} for account address {} was provided
    ", DEVNET_OZ_CLASS_HASH_CAIRO_0, DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS});
}

#[tokio::test]
pub async fn test_nonexistent_account_address_and_nonexistent_class_hash() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x202",
        "--private-key",
        "0x456",
        "--class-hash",
        "0x101",
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stderr_eq(indoc! {r"
        Command: account import
        Error: Class with hash 0x101 is not declared, try using --class-hash with a hash of the declared class
    "});
}

#[tokio::test]
pub async fn test_nonexistent_account_address() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key",
        "0x456",
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stderr_eq(indoc! {r"
        Command: account import
        Error: Class hash for the account address 0x123 could not be found. Please provide the class hash
    "});
}

#[test_case("--url", URL, "with_url"; "with_url")]
#[test_case("--network", "devnet", "with_network"; "with_network")]
#[tokio::test]
pub async fn test_happy_case_add_profile(rpc_flag: &str, rpc_value: &str, case_name: &str) {
    let tempdir = tempdir().expect("Failed to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        rpc_flag,
        rpc_value,
        "--name",
        "my_account_import",
        "--address",
        "0x1",
        "--private-key",
        "0x2",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
        "--add-profile",
        "my_account_import",
    ];

    let output = runner(&args).current_dir(tempdir.path()).assert();

    let config_path = Utf8PathBuf::from_path_buf(tempdir.path().join("snfoundry.toml"))
        .unwrap()
        .canonicalize_utf8()
        .unwrap();

    assert_stdout_contains(
        output,
        format!("Add Profile:  Profile my_account_import successfully added to {config_path}"),
    );

    let accounts_contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");
    let config_contents = fs::read_to_string(tempdir.path().join("snfoundry.toml"))
        .expect("Unable to read snfoundry.toml");

    set_snapshot_suffix!("{case_name}_accounts.json");
    insta::assert_snapshot!(accounts_contents);

    set_snapshot_suffix!("{case_name}_snfoundry.toml");
    insta::assert_snapshot!(config_contents);
}

#[tokio::test]
pub async fn test_detect_deployed() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS,
        "--private-key",
        "0x5",
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stdout_eq(indoc! {r"
        Success: Account imported successfully

        Account Name: my_account_import
    "});

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_missing_arguments() {
    let args = vec![
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
    ];

    let snapbox = runner(&args);
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        indoc! {r"
        error: the following required arguments were not provided:
          --address <ADDRESS>
          --type <ACCOUNT_TYPE>
        "},
    );
}

#[tokio::test]
pub async fn test_private_key_from_file() {
    let temp_dir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";
    let private_key_file = "my_private_key";

    fs::write(temp_dir.path().join(private_key_file), "0x456").unwrap();

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key-file",
        private_key_file,
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());

    snapbox.assert().stdout_eq(indoc! {r"
        Success: Account imported successfully

        Account Name: my_account_import
    "});

    let contents = fs::read_to_string(temp_dir.path().join(accounts_file))
        .expect("Unable to read created file");

    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_accept_only_one_private_key() {
    let args = vec![
        "account",
        "import",
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key",
        "0x456",
        "--private-key-file",
        "my_private_key",
    ];

    let snapbox = runner(&args);
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        "error: the argument '--private-key <PRIVATE_KEY>' cannot be used with '--private-key-file <PRIVATE_KEY_FILE_PATH>'",
    );
}

#[tokio::test]
pub async fn test_invalid_private_key_file_path() {
    let args = vec![
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key-file",
        "my_private_key",
        "--type",
        "oz",
    ];

    let snapbox = runner(&args);
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        formatdoc! {r"
        Command: account import
        Error: Failed to obtain private key from the file my_private_key

        Caused by:
            No such file or directory [..]
        "},
    );
}

#[tokio::test]
pub async fn test_invalid_private_key_in_file() {
    let temp_dir = tempdir().expect("Unable to create a temporary directory");
    let private_key_file = "my_private_key";

    fs::write(
        temp_dir.path().join(private_key_file),
        "invalid private key",
    )
    .unwrap();

    let args = vec![
        "--accounts-file",
        "accounts.json",
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key-file",
        private_key_file,
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        indoc! {r"
        Command: account import
        Error: Failed to obtain private key from the file my_private_key

        Caused by:
            failed to create Felt from string: invalid dec string
        "},
    );
}

#[tokio::test]
pub async fn test_private_key_as_int_in_file() {
    let temp_dir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";
    let private_key_file = "my_private_key";

    fs::write(temp_dir.path().join(private_key_file), "1110").unwrap();

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS,
        "--private-key-file",
        private_key_file,
        "--type",
        "oz",
    ];

    runner(&args)
        .current_dir(temp_dir.path())
        .assert()
        .success();

    let contents = fs::read_to_string(temp_dir.path().join(accounts_file))
        .expect("Unable to read created file");

    insta::assert_snapshot!(contents);
}

#[test_case(false; "absent_accounts_file")]
#[test_case(true; "existing_v1_accounts_file")]
#[tokio::test]
pub async fn test_profile_already_exists(existing_accounts: bool) {
    let tempdir = copy_config_to_tempdir("tests/data/files/snfoundry_correct.toml", None);
    let accounts_path = tempdir.path().join("accounts.json");
    let config_path = tempdir.path().join("snfoundry.toml");
    if existing_accounts {
        fs::copy(crate::helpers::constants::ACCOUNT_FILE_PATH, &accounts_path).unwrap();
    }
    let accounts_before = fs::read(&accounts_path).ok();
    let config_before = fs::read(&config_path).unwrap();

    let output = runner(&[
        "--accounts-file",
        "accounts.json",
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS,
        "--private-key",
        "0x456",
        "--type",
        "oz",
        "--add-profile",
        "default",
    ])
    .current_dir(tempdir.path())
    .assert()
    .failure();

    assert_stderr_contains(
        output,
        indoc! {r"
        Command: account import
        Error: Failed to add profile = default to the snfoundry.toml. Profile already exists
        "},
    );
    assert_eq!(fs::read(&accounts_path).ok(), accounts_before);
    assert_eq!(fs::read(&config_path).unwrap(), config_before);
    assert!(!tempdir.path().join("accounts.json.v1.bak").exists());
}

#[tokio::test]
pub async fn test_empty_config_add_profile() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    File::create(tempdir.path().join(CONFIG_FILENAME)).unwrap();
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS,
        "--private-key",
        "0x456",
        "--type",
        "oz",
        "--add-profile",
        "random",
    ];

    let output = runner(&args).current_dir(tempdir.path()).assert();

    let config_path = Utf8PathBuf::from_path_buf(tempdir.path().join("snfoundry.toml"))
        .unwrap()
        .canonicalize_utf8()
        .unwrap();

    assert_stdout_contains(
        output,
        format!("Add Profile:  Profile random successfully added to {config_path}"),
    );
    let current_dir_utf8 = Utf8PathBuf::try_from(tempdir.path().to_path_buf()).unwrap();

    let contents = fs::read_to_string(current_dir_utf8.join("snfoundry.toml"))
        .expect("Unable to read snfoundry.toml");
    assert!(contents.contains("[sncast.random]"));
    assert!(contents.contains("account = \"my_account_import\""));
    assert!(contents.contains(&format!("url = \"{URL}\"")));
}

#[tokio::test]
pub async fn test_happy_case_valid_address_computation() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x3d8e70d1cbeca6eed8d4cf58fe812b24e741112730903dc91486afe9a5130cc",
        "--private-key",
        "0x2",
        "--salt",
        "0x3",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stdout_eq(indoc! {r"
        Success: Account imported successfully

        Account Name: my_account_import
    "});

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_invalid_address_computation() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key",
        "0x456",
        "--salt",
        "0x789",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());
    let computed_address = "0x7298d9fc4bde13623bd53f4adb0110bd77ab5f3f3675402b5dfb418e149e56a";
    snapbox.assert().stderr_eq(formatdoc! {r"
        Command: account import
        Error: Computed address {computed_address} does not match the provided address 0x123. Please ensure that the provided salt, class hash, and account type are correct.
    "});
}

#[tokio::test]
pub async fn test_happy_case_default_name_generation() {
    let tempdir = tempdir().expect("Unable to create a temporary directory");
    let accounts_file = "accounts.json";

    let import_args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--url",
        URL,
        "--address",
        "0x123",
        "--private-key",
        "0x456",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
    ];

    let delete_args = vec![
        "--accounts-file",
        &accounts_file,
        "account",
        "delete",
        "--name",
        "account-2",
        "--network-name",
        "alpha-sepolia",
    ];

    for i in 0..3 {
        let snapbox = runner(&import_args).current_dir(tempdir.path());
        snapbox.assert().stdout_eq(formatdoc! {r"
        Success: Account imported successfully

        Account Name: account-{id}
    ", id = i + 1});
    }

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    set_snapshot_suffix!("1_import");
    insta::assert_snapshot!(contents);

    let snapbox = runner(&delete_args).current_dir(tempdir.path()).stdin("Y");
    snapbox.assert().success().stdout_eq(indoc! {r"
        [WARNING] Network name `alpha-sepolia` is deprecated, use `--chain-id SN_SEPOLIA` instead
        Success: Account deleted

        Account successfully removed
    "});

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    set_snapshot_suffix!("2_delete");
    insta::assert_snapshot!(contents);

    let snapbox = runner(&import_args).current_dir(tempdir.path());
    snapbox.assert().stdout_eq(indoc! {r"
        Success: Account imported successfully

        Account Name: account-2
    "});

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    set_snapshot_suffix!("3_import");
    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_import_with_address_alias() {
    let tempdir = copy_config_to_tempdir("tests/data/files/snfoundry_aliases.toml", None);
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--name",
        "my_account_import",
        "--address",
        "@map",
        "--private-key",
        "0x456",
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stdout_eq(indoc! {r"
        Success: Account imported successfully

        Account Name: my_account_import
    "});

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_import_with_class_hash_alias() {
    let tempdir = copy_config_to_tempdir("tests/data/files/snfoundry_aliases.toml", None);
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key",
        "0x456",
        "--class-hash",
        "@map-class",
        "--type",
        "oz",
    ];

    let snapbox = runner(&args).current_dir(tempdir.path());

    snapbox.assert().stdout_eq(indoc! {r"
        Success: Account imported successfully

        Account Name: my_account_import
    "});

    let contents = fs::read_to_string(tempdir.path().join(accounts_file))
        .expect("Unable to read created file");

    insta::assert_snapshot!(contents);
}

#[tokio::test]
pub async fn test_import_with_unknown_address_alias() {
    let tempdir = copy_config_to_tempdir("tests/data/files/snfoundry_aliases.toml", None);
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--name",
        "my_account_import",
        "--address",
        "@unknown",
        "--private-key",
        "0x456",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
    ];

    let output = runner(&args).current_dir(tempdir.path()).assert().failure();

    assert_stderr_contains(
        output,
        indoc! {r"
            Command: account import
            Error: Invalid contract address

            Caused by:
                Alias `unknown` not found in config
        "},
    );
}

#[tokio::test]
pub async fn test_import_with_unknown_class_hash_alias() {
    let tempdir = copy_config_to_tempdir("tests/data/files/snfoundry_aliases.toml", None);
    let accounts_file = "accounts.json";

    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--name",
        "my_account_import",
        "--address",
        "0x123",
        "--private-key",
        "0x456",
        "--class-hash",
        "@unknown",
        "--type",
        "oz",
    ];

    let output = runner(&args).current_dir(tempdir.path()).assert().failure();

    assert_stderr_contains(
        output,
        indoc! {r"
            Command: account import
            Error: Invalid class hash

            Caused by:
                Alias `unknown` not found in config
        "},
    );
}

#[tokio::test]
pub async fn test_use_url_from_config() {
    let temp_dir = copy_config_to_tempdir("tests/data/files/snfoundry_correct.toml", None);
    let accounts_file = "accounts.json";
    let args = vec![
        "--accounts-file",
        accounts_file,
        "account",
        "import",
        "--address",
        DEVNET_PREDEPLOYED_ACCOUNT_ADDRESS,
        "--private-key",
        "0x456",
        "--type",
        "oz",
    ];

    let snapbox = runner(&args)
        .env("SNCAST_FORCE_SHOW_EXPLORER_LINKS", "1")
        .current_dir(temp_dir.path());

    snapbox.assert().success();
}

#[tokio::test]
async fn native_keystore_import_persists_absolute_invocation_path() {
    use sncast::signers::KeystoreFile;
    use starknet_types_core::felt::Felt;

    let directory = tempdir().unwrap();
    let cwd = Utf8PathBuf::try_from(directory.path().canonicalize().unwrap()).unwrap();
    let key = cwd.join("keys/alice.json");
    KeystoreFile::create(&key, Felt::ONE, "secret").unwrap();
    let original_key = fs::read(&key).unwrap();
    runner(&[
        "--accounts-file",
        "registry/accounts.json",
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "alice",
        "--address",
        "0x123",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
        "--keystore",
        "keys/alice.json",
        "--keystore-password-env",
        "NATIVE_KEY_PASSWORD",
        "--silent",
    ])
    .current_dir(&cwd)
    .env_remove("SNCAST_KEYSTORE_PASSWORD")
    .env("NATIVE_KEY_PASSWORD", "secret")
    .stdin("")
    .assert()
    .success();

    let registry: serde_json::Value =
        serde_json::from_slice(&fs::read(cwd.join("registry/accounts.json")).unwrap()).unwrap();
    let signer = &registry["accounts"]["SN_SEPOLIA"]["alice"]["signer"];
    assert_eq!(signer["path"], key.as_str());
    assert_eq!(signer["password_env"], "NATIVE_KEY_PASSWORD");
    assert_eq!(signer["type"], "keystore");
    assert_eq!(fs::read(&key).unwrap(), original_key);
}

#[tokio::test]
async fn native_keystore_import_does_not_fall_back_when_password_env_unset() {
    use sncast::signers::KeystoreFile;
    use starknet_types_core::felt::Felt;

    let directory = tempdir().unwrap();
    let cwd = Utf8PathBuf::try_from(directory.path().canonicalize().unwrap()).unwrap();
    KeystoreFile::create(&cwd.join("alice.json"), Felt::ONE, "secret").unwrap();

    let output = runner(&[
        "--accounts-file",
        "accounts.json",
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "alice",
        "--address",
        "0x123",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
        "--keystore",
        "alice.json",
        "--keystore-password-env",
        "NATIVE_KEY_PASSWORD",
        "--silent",
    ])
    .current_dir(&cwd)
    .env_remove("NATIVE_KEY_PASSWORD")
    .env("SNCAST_KEYSTORE_PASSWORD", "secret")
    .stdin("")
    .assert()
    .failure();

    assert_stderr_contains(
        output,
        "Error: keystore password environment variable `NATIVE_KEY_PASSWORD` is not set; set it or use an interactive terminal",
    );
    assert!(!cwd.join("accounts.json").exists());
}

#[tokio::test]
async fn keystore_import_rejects_taken_name_before_password_prompt() {
    use sncast::signers::KeystoreFile;
    use starknet_types_core::felt::Felt;

    let directory = tempdir().unwrap();
    let cwd = Utf8PathBuf::try_from(directory.path().canonicalize().unwrap()).unwrap();
    fs::copy(ACCOUNT_FILE_PATH, cwd.join("accounts.json")).unwrap();
    let accounts_before = fs::read(cwd.join("accounts.json")).unwrap();
    KeystoreFile::create(&cwd.join("alice.json"), Felt::ONE, "secret").unwrap();

    // No password is available, so reaching the password prompt would fail with a different error.
    let output = runner(&[
        "--accounts-file",
        "accounts.json",
        "account",
        "import",
        "--url",
        URL,
        "--name",
        "user1",
        "--address",
        "0x123",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--type",
        "oz",
        "--keystore",
        "alice.json",
        "--silent",
    ])
    .current_dir(&cwd)
    .env_remove("SNCAST_KEYSTORE_PASSWORD")
    .stdin("")
    .assert()
    .failure();

    assert_stderr_contains(
        output,
        "Error: account `user1` already exists for chain ID `SN_SEPOLIA`",
    );
    assert_eq!(
        fs::read(cwd.join("accounts.json")).unwrap(),
        accounts_before
    );
}
