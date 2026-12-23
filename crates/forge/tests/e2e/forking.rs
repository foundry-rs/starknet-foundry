use super::common::runner::{
    BASE_FILE_PATTERNS, Package, runner, setup_package_with_file_patterns, test_runner,
};
use assert_fs::TempDir;
use assert_fs::fixture::{FileWriteStr, PathChild};
use camino::Utf8PathBuf;
use cheatnet::forking::cache::cache_file_path_from_fork_config;
use forge_runner::build_trace_data::TRACE_DIR;
use indoc::{formatdoc, indoc};
use serde_json::{Value, json};
use shared::cache::DEFAULT_CACHE_DIR;
use shared::test_utils::node_url::testnet_node_url;
use shared::test_utils::output_assert::assert_stdout_contains;
use starknet_api::block::BlockNumber;
use std::fs;

#[test]
fn without_cache() {
    let temp =
        setup_package_with_file_patterns(Package::Name("forking".to_string()), BASE_FILE_PATTERNS);

    let output = test_runner(&temp)
        .arg("forking::tests::test_fork_simple")
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 4 test(s) from forking package
        Running 4 test(s) from src/
        [PASS] forking::tests::test_fork_simple [..]
        [PASS] forking::tests::test_fork_simple_number_hex [..]
        [PASS] forking::tests::test_fork_simple_hash_hex [..]
        [PASS] forking::tests::test_fork_simple_hash_number [..]
        Tests: 4 passed, 0 failed, 0 ignored, 2 filtered out
        "},
    );
}

#[test]
/// The cache file at `forking/$DEFAULT_CACHE_DIR` was modified to have different value stored
/// that this from the real network. We use it to verify that values from cache are actually used.
///
/// The test that passed when using data from network, should fail for fabricated data.
fn with_cache() {
    let temp = setup_package_with_file_patterns(
        Package::Name("forking".to_string()),
        &[
            BASE_FILE_PATTERNS,
            &[&format!("{DEFAULT_CACHE_DIR}/*.json")],
        ]
        .concat(),
    );

    let cache_dir = Utf8PathBuf::from_path_buf(temp.path().join(DEFAULT_CACHE_DIR)).unwrap();
    let expected_cache_file =
        cache_file_path_from_fork_config(&testnet_node_url(), BlockNumber(54060), &cache_dir);
    assert!(
        expected_cache_file.exists(),
        "Cache file name in tests/data/forking/{DEFAULT_CACHE_DIR}/ does not match the testnet node URL. Rename it to `{}`",
        expected_cache_file.file_name().unwrap()
    );

    let output = test_runner(&temp)
        .args(["--exact", "forking::tests::test_fork_simple"])
        .assert()
        .code(1);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 1 test(s) from forking package
        Running 1 test(s) from src/
        [FAIL] forking::tests::test_fork_simple

        Failure data:
            0x42616c616e63652073686f756c642062652030 ('Balance should be 0')

        Tests: 0 passed, 1 failed, 0 ignored, 5 filtered out

        Failures:
            forking::tests::test_fork_simple
        "},
    );
}

#[test]
fn with_clean_cache() {
    let temp = setup_package_with_file_patterns(
        Package::Name("forking".to_string()),
        &[
            BASE_FILE_PATTERNS,
            &[&format!("{DEFAULT_CACHE_DIR}/*.json")],
        ]
        .concat(),
    );

    runner(&temp).args(["clean", "cache"]).assert().code(0);

    let output = test_runner(&temp)
        .args(["--exact", "forking::tests::test_fork_simple"])
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 1 test(s) from forking package
        Running 1 test(s) from src/
        [PASS] forking::tests::test_fork_simple [..]
        Tests: 1 passed, 0 failed, 0 ignored, 5 filtered out
        "},
    );
}

#[test]
fn with_custom_cache_dir() {
    let temp = setup_package_with_file_patterns(
        Package::Name("forking".to_string()),
        &[
            BASE_FILE_PATTERNS,
            &[&format!("{DEFAULT_CACHE_DIR}/*.json")],
        ]
        .concat(),
    );

    let default_cache_dir = temp.path().join(DEFAULT_CACHE_DIR);
    let custom_cache_dir = temp.path().join("custom_cache");
    fs::rename(&default_cache_dir, &custom_cache_dir).unwrap();

    let output = test_runner(&temp)
        .env("SNFOUNDRY_CACHE", &custom_cache_dir)
        .args(["--exact", "forking::tests::test_fork_simple"])
        .assert()
        .code(1);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 1 test(s) from forking package
        Running 1 test(s) from src/
        [FAIL] forking::tests::test_fork_simple

        Failure data:
            0x42616c616e63652073686f756c642062652030 ('Balance should be 0')

        Tests: 0 passed, 1 failed, 0 ignored, 5 filtered out

        Failures:
            forking::tests::test_fork_simple
        "},
    );
}

#[test]
fn printing_latest_block_number() {
    let temp = setup_package_with_file_patterns(
        Package::Name("forking".to_string()),
        &[
            BASE_FILE_PATTERNS,
            &[&format!("{DEFAULT_CACHE_DIR}/*.json")],
        ]
        .concat(),
    );
    let url = testnet_node_url();

    let output = test_runner(&temp)
        .args(["--exact", "forking::tests::print_block_number_when_latest"])
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        formatdoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 1 test(s) from forking package
        Running 1 test(s) from src/
        [PASS] forking::tests::print_block_number_when_latest [..]
        Tests: 1 passed, 0 failed, 0 ignored, 5 filtered out

        Latest block number = [..] for url = {url}
        "},
    );
}

#[test]
fn with_skip_fork_tests_env() {
    let temp =
        setup_package_with_file_patterns(Package::Name("forking".to_string()), BASE_FILE_PATTERNS);

    let output = test_runner(&temp)
        .env("SNFORGE_IGNORE_FORK_TESTS", "1")
        .arg("forking::tests::test_fork_simple")
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 4 test(s) from forking package
        Running 4 test(s) from src/
        [IGNORE] forking::tests::test_fork_simple
        [IGNORE] forking::tests::test_fork_simple_number_hex
        [IGNORE] forking::tests::test_fork_simple_hash_hex
        [IGNORE] forking::tests::test_fork_simple_hash_number
        Tests: 0 passed, 0 failed, 4 ignored, 2 filtered out
        "},
    );
}

#[test]
fn block_numbers() {
    let temp = setup_block_numbers_package();

    // Filters select all blocks of a test, by the name of the test in code.
    let output = test_runner(&temp)
        .args([
            "--exact",
            "forking_integrationtest::block_numbers::per_block",
        ])
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 2 test(s) from forking package
        Running 0 test(s) from src/
        Running 2 test(s) from tests/
        [PASS] forking_integrationtest::block_numbers::per_block (block: 54060, [..])
        [PASS] forking_integrationtest::block_numbers::per_block (block: 54061, [..])
        Tests: 2 passed, 0 failed, 0 ignored, 7 filtered out
        "},
    );

    // Each block is reported separately under the name of the test.
    let output = test_runner(&temp)
        .args([
            "--exact",
            "forking_integrationtest::block_numbers::per_block_fails",
        ])
        .assert()
        .code(1);

    assert_stdout_contains(
        output,
        indoc! {r#"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 2 test(s) from forking package
        Running 0 test(s) from src/
        Running 2 test(s) from tests/
        [PASS] forking_integrationtest::block_numbers::per_block_fails (block: 54060, [..])
        [FAIL] forking_integrationtest::block_numbers::per_block_fails (block: 54061)

        Failure data:
            "wrong block"

        Tests: 1 passed, 1 failed, 0 ignored, 7 filtered out

        Failures:
            forking_integrationtest::block_numbers::per_block_fails (block: 54061)
        "#},
    );

    // A skipped test counts as one filtered out test, however many blocks it lists.
    let output = test_runner(&temp)
        .args([
            "forking_integrationtest::block_numbers",
            "--skip",
            "per_block_fails",
        ])
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 2 test(s) from forking package
        Running 0 test(s) from src/
        Running 2 test(s) from tests/
        [PASS] forking_integrationtest::block_numbers::per_block (block: 54060, [..])
        [PASS] forking_integrationtest::block_numbers::per_block (block: 54061, [..])
        Tests: 2 passed, 0 failed, 0 ignored, 7 filtered out
        "},
    );
}

#[test]
#[cfg_attr(feature = "cairo-native", ignore = "Native doesn't support trace yet")]
fn block_numbers_save_trace_data() {
    let temp = setup_block_numbers_package();

    // Trace data of each block is saved to a separate file
    test_runner(&temp)
        .args([
            "--exact",
            "forking_integrationtest::block_numbers::per_block",
            "--save-trace-data",
        ])
        .assert()
        .code(0);

    for block_number in [54060, 54061] {
        assert!(
            temp.join(TRACE_DIR)
                .join(format!(
                    "forking_integrationtest_block_numbers_per_block_#block_{block_number}.json"
                ))
                .exists()
        );
    }
}

#[test]
fn block_numbers_json() {
    let temp = setup_block_numbers_package();
    let name = "forking_integrationtest::block_numbers::per_block_fails";

    let output = test_runner(&temp)
        .args(["--json", "--exact", name])
        .assert()
        .code(1);

    let messages: Vec<Value> = output
        .get_output()
        .stdout
        .split(|&byte| byte == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect();

    // Each block is reported as a separate result under the name of the test
    let results: Vec<_> = messages
        .iter()
        .filter(|message| message["name"] == name)
        .map(|result| (result["block_number"].clone(), result["status"].clone()))
        .collect();
    assert_eq!(
        results.len(),
        2,
        "Expected a result per block, got: {messages:#?}"
    );
    assert!(results.contains(&(json!(54060), json!("passed"))));
    assert!(results.contains(&(json!(54061), json!("failed"))));

    let failed_tests = messages
        .iter()
        .find_map(|message| message.get("failed_tests"))
        .expect("Missing JSON failed tests");
    assert_eq!(
        failed_tests,
        &json!([{ "name": name, "block_number": 54061 }])
    );
}

#[test]
fn block_numbers_rerun_failed() {
    let temp = setup_block_numbers_package();
    let name = "forking_integrationtest::block_numbers::per_block_fails";

    // Only block 54061 fails
    test_runner(&temp).args(["--exact", name]).assert().code(1);

    // Only the block that failed is rerun
    let output = test_runner(&temp)
        .args(["--rerun-failed", name])
        .assert()
        .code(1);

    assert_stdout_contains(
        output,
        indoc! {r#"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 1 test(s) from forking package
        Running 0 test(s) from src/
        Running 1 test(s) from tests/
        [FAIL] forking_integrationtest::block_numbers::per_block_fails (block: 54061)

        Failure data:
            "wrong block"

        Tests: 0 passed, 1 failed, 0 ignored, [..] filtered out

        Failures:
            forking_integrationtest::block_numbers::per_block_fails (block: 54061)
        "#},
    );
}

fn setup_block_numbers_package() -> TempDir {
    let temp =
        setup_package_with_file_patterns(Package::Name("forking".to_string()), BASE_FILE_PATTERNS);
    temp.child("tests/block_numbers.cairo")
        .write_str(&formatdoc!(
            r#"
            #[test]
            #[fork(url: "{}", block_numbers: [54060, 54061])]
            fn per_block() {{
                let block_number = starknet::get_block_info().unbox().block_number;
                assert!(block_number == 54060 || block_number == 54061);
            }}

            #[test]
            #[fork(url: "{}", block_numbers: [54060, 54061])]
            fn per_block_fails() {{
                let block_number = starknet::get_block_info().unbox().block_number;
                assert!(block_number == 54060, "wrong block");
            }}
            "#,
            testnet_node_url(),
            testnet_node_url()
        ))
        .unwrap();
    temp
}

#[test]
#[cfg_attr(feature = "cairo-native", ignore = "Native doesn't support debugger")]
fn block_numbers_launch_debugger_fails() {
    let temp =
        setup_package_with_file_patterns(Package::Name("forking".to_string()), BASE_FILE_PATTERNS);

    let manifest_path = temp.child("Scarb.toml");
    let existing = fs::read_to_string(&manifest_path).unwrap();
    manifest_path
        .write_str(&formatdoc!(
            "{existing}
            [profile.dev.cairo]
            unstable-add-statements-code-locations-debug-info = true
            unstable-add-statements-functions-debug-info = true
            add-functions-debug-info = true
            skip-optimizations = true
            add-types-debug-info = true",
        ))
        .unwrap();

    temp.child("tests/block_numbers.cairo")
        .write_str(&formatdoc!(
            r#"
            #[test]
            #[fork(url: "{url}", block_numbers: [54060, 54061])]
            fn per_block() {{}}

            #[test]
            #[ignore]
            #[fork(url: "{url}", block_numbers: [54060, 54061])]
            fn per_block_ignored() {{}}
            "#,
            url = testnet_node_url(),
        ))
        .unwrap();

    let output = test_runner(&temp)
        .args([
            "--exact",
            "forking_integrationtest::block_numbers::per_block",
            "--launch-debugger",
        ])
        .assert()
        .code(2);

    assert_stdout_contains(
        output,
        "[ERROR] --launch-debugger is not supported for tests forking multiple blocks",
    );

    // An ignored test is not started, so the debugger can be launched
    let output = test_runner(&temp)
        .args([
            "--exact",
            "forking_integrationtest::block_numbers::per_block_ignored",
            "--launch-debugger",
        ])
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 2 test(s) from forking package
        Running 0 test(s) from src/
        Running 2 test(s) from tests/
        [IGNORE] forking_integrationtest::block_numbers::per_block_ignored (block: 54060)
        [IGNORE] forking_integrationtest::block_numbers::per_block_ignored (block: 54061)
        Tests: 0 passed, 0 failed, 2 ignored, [..] filtered out
        "},
    );
}
