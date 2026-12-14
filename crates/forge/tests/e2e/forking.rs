use super::common::runner::{
    BASE_FILE_PATTERNS, Package, runner, setup_package_with_file_patterns, test_runner,
};
use assert_fs::fixture::{FileWriteStr, PathChild};
use camino::Utf8PathBuf;
use cheatnet::forking::cache::cache_file_path_from_fork_config;
use indoc::{formatdoc, indoc};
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
fn block_numbers_filtering_selects_all_blocks() {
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
            "#,
            testnet_node_url()
        ))
        .unwrap();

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
        [PASS] forking_integrationtest::block_numbers::per_block_block_54060 [..]
        [PASS] forking_integrationtest::block_numbers::per_block_block_54061 [..]
        Tests: 2 passed, 0 failed, 0 ignored, 6 filtered out
        "},
    );

    // Selecting a single block is not supported.
    let output = test_runner(&temp)
        .arg("per_block_block_54061")
        .assert()
        .code(0);

    assert_stdout_contains(
        output,
        indoc! {r"
        [..]Compiling[..]
        [..]Finished[..]


        Collected 0 test(s) from forking package
        Tests: 0 passed, 0 failed, 0 ignored, 7 filtered out
        "},
    );
}
