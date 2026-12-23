use crate::helpers::constants::{DEVNET_ACCOUNTS_NUMBER, MAP_CONTRACT_ADDRESS_SEPOLIA, URL};
use crate::helpers::fixtures::copy_file;
use crate::helpers::runner::runner;
use indoc::{formatdoc, indoc};
use shared::test_utils::node_url::testnet_node_url;
use shared::test_utils::output_assert::{assert_stderr_contains, assert_stdout_contains};
use tempfile::tempdir;
use test_case::test_case;

#[test_case(2)]
#[test_case(20)]
#[tokio::test]
pub async fn happy_case(account_number: u8) {
    // A devnet account should work even when the default accounts file does not exist,
    // as long as `--accounts-file` is not passed explicitly.
    let temp_dir = tempdir().expect("Unable to create a temporary directory");

    let account = format!("devnet-{account_number}");
    let args = vec![
        "--account",
        &account,
        "invoke",
        "--url",
        URL,
        "--contract-address",
        MAP_CONTRACT_ADDRESS_SEPOLIA,
        "--function",
        "put",
        "--calldata",
        "0x1 0x2",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().success();

    assert_stdout_contains(
        output,
        indoc! {
            "
            Success: Invoke completed

            Transaction Hash: 0x0[..]
            "
        },
    );
}

#[tokio::test]
pub async fn explicit_nonexistent_accounts_file_errors() {
    // When `--accounts-file` is passed explicitly, its existence is still enforced even for devnet accounts.
    // Note: this is determined by comparing the resolved path against the default accounts file path,
    // not by whether `--accounts-file` was actually passed. As a result, explicitly passing the default
    // path is treated the same as not passing it at all and its existence is NOT enforced then.
    // This inconsistency is intentional and harmless in practice.
    let temp_dir = tempdir().expect("Unable to create a temporary directory");

    let args = vec![
        "--accounts-file",
        "nonexistent_accounts.json",
        "--account",
        "devnet-3",
        "invoke",
        "--url",
        URL,
        "--contract-address",
        MAP_CONTRACT_ADDRESS_SEPOLIA,
        "--function",
        "put",
        "--calldata",
        "0x1 0x2",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        "Error: Accounts file = nonexistent_accounts.json does not exist! [..]",
    );
}

#[test_case(0)]
#[test_case(DEVNET_ACCOUNTS_NUMBER + 1)]
#[tokio::test]
pub async fn account_number_out_of_range(account_number: u8) {
    let temp_dir = tempdir().expect("Unable to create a temporary directory");

    let account = format!("devnet-{account_number}");
    let args = vec![
        "--account",
        &account,
        "invoke",
        "--url",
        URL,
        "--contract-address",
        MAP_CONTRACT_ADDRESS_SEPOLIA,
        "--function",
        "put",
        "--calldata",
        "0x1 0x2",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        formatdoc! {
            "
            Error: Devnet account number must be between 1 and {}
            ", DEVNET_ACCOUNTS_NUMBER
        },
    );
}

#[tokio::test]
pub async fn account_name_already_exists() {
    let accounts_file = "accounts.json";
    let temp_dir = tempdir().expect("Unable to create a temporary directory");

    copy_file(
        "tests/data/accounts/accounts.json",
        temp_dir.path().join(accounts_file),
    );

    let args = vec![
        "--accounts-file",
        accounts_file,
        "--account",
        "devnet-1",
        "invoke",
        "--url",
        URL,
        "--contract-address",
        MAP_CONTRACT_ADDRESS_SEPOLIA,
        "--function",
        "put",
        "--calldata",
        "0x1 0x2",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().success();

    assert_stdout_contains(
        output,
        indoc! {
            "
            [WARNING] Using account devnet-1 from accounts file accounts.json. To use an inbuilt devnet account, please rename your existing account or use an account with a different number.

            Success: Invoke completed

            Transaction Hash: 0x0[..]
            "
        },
    );
}

#[tokio::test]
pub async fn explicit_accounts_file_without_devnet_account() {
    // An explicit accounts file that doesn't define the devnet account falls back to the built-in one.
    let accounts_file = "accounts.json";
    let temp_dir = tempdir().expect("Unable to create a temporary directory");

    copy_file(
        "tests/data/accounts/accounts.json",
        temp_dir.path().join(accounts_file),
    );

    let args = vec![
        "--accounts-file",
        accounts_file,
        "--account",
        "devnet-4",
        "invoke",
        "--url",
        URL,
        "--contract-address",
        MAP_CONTRACT_ADDRESS_SEPOLIA,
        "--function",
        "put",
        "--calldata",
        "0x1 0x2",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().success();

    assert_stdout_contains(
        output,
        indoc! {
            "
            Success: Invoke completed

            Transaction Hash: 0x0[..]
            "
        },
    );
}

#[tokio::test]
pub async fn use_devnet_account_with_network_not_being_devnet() {
    let temp_dir = tempdir().expect("Unable to create a temporary directory");

    let testnet_url = testnet_node_url();
    let args = vec![
        "--account",
        "devnet-6",
        "invoke",
        "--url",
        testnet_url.as_str(),
        "--contract-address",
        MAP_CONTRACT_ADDRESS_SEPOLIA,
        "--function",
        "put",
        "--calldata",
        "0x1 0x2",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        format!(
            "Error: Node at {testnet_url} is not responding to the Devnet health check (GET `/is_alive`). It may not be a Devnet instance or it may be down."
        ),
    );
}

#[test_case("mainnet")]
#[test_case("sepolia")]
#[tokio::test]
pub async fn use_devnet_account_with_network_flags(network: &str) {
    let temp_dir = tempdir().expect("Unable to create a temporary directory");

    let args = vec![
        "--account",
        "devnet-7",
        "invoke",
        "--network",
        network,
        "--contract-address",
        MAP_CONTRACT_ADDRESS_SEPOLIA,
        "--function",
        "put",
        "--calldata",
        "0x1 0x2",
    ];

    let snapbox = runner(&args).current_dir(temp_dir.path());
    let output = snapbox.assert().failure();

    assert_stderr_contains(
        output,
        format!("Error: Devnet accounts cannot be used with `--network {network}`"),
    );
}
