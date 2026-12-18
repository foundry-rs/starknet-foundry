use std::fs;

use crate::helpers::{
    constants::{
        DEVNET_OZ_CLASS_HASH_CAIRO_0, MAP_CONTRACT_ADDRESS_SEPOLIA,
        MAP_CONTRACT_CLASS_HASH_SEPOLIA, URL,
    },
    runner::runner,
};
use indoc::indoc;
use shared::test_utils::output_assert::assert_stderr_contains;
use tempfile::{Builder, TempPath};

fn create_file(suffix: &str) -> TempPath {
    Builder::new()
        .suffix(suffix)
        .tempfile()
        .unwrap()
        .into_temp_path()
}

#[test]
fn generates_expected_interface() {
    let path = create_file(".cairo");
    fs::remove_file(&path).unwrap();
    runner(&[
        "utils",
        "generate-interface",
        "--class-hash",
        MAP_CONTRACT_CLASS_HASH_SEPOLIA,
        "--url",
        URL,
        path.to_str().unwrap(),
    ])
    .assert()
    .success();

    assert_eq!(
        fs::read_to_string(path).unwrap(),
        indoc! {"
            #[starknet::interface]
            pub trait IMap<T> {
                fn put(ref self: T, key: felt252, value: felt252);
                fn get(self: @T, key: felt252) -> felt252;
            }
        "}
    );
}

#[test]
fn hash_and_address_generate_identical_files() {
    let hash_path = create_file(".cairo");
    let address_path = create_file(".cairo");
    fs::remove_file(&hash_path).unwrap();
    fs::remove_file(&address_path).unwrap();

    for (flag, identifier, path) in [
        ("--class-hash", MAP_CONTRACT_CLASS_HASH_SEPOLIA, &hash_path),
        (
            "--contract-address",
            MAP_CONTRACT_ADDRESS_SEPOLIA,
            &address_path,
        ),
    ] {
        runner(&[
            "utils",
            "generate-interface",
            flag,
            identifier,
            "--url",
            URL,
            path.to_str().unwrap(),
        ])
        .assert()
        .success();
    }

    assert_eq!(
        fs::read(hash_path).unwrap(),
        fs::read(address_path).unwrap()
    );
}

#[test]
fn existing_file_requires_force() {
    let path = create_file(".cairo");
    fs::write(&path, "original").unwrap();
    let args = [
        "utils",
        "generate-interface",
        "--class-hash",
        MAP_CONTRACT_CLASS_HASH_SEPOLIA,
        "--url",
        URL,
        path.to_str().unwrap(),
    ];

    let output = runner(&args).assert().failure();
    assert_stderr_contains(
        output,
        indoc! {"
            Command: utils generate-interface
            Error: The output file already exists. Use --force to replace it
        "},
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");

    runner(&args).arg("--force").assert().success();
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("#[starknet::interface]")
    );
}

#[test]
fn rejects_invalid_extension() {
    let invalid_path = create_file(".foo");
    fs::remove_file(&invalid_path).unwrap();
    let output = runner(&[
        "utils",
        "generate-interface",
        "--class-hash",
        MAP_CONTRACT_CLASS_HASH_SEPOLIA,
        "--url",
        URL,
        invalid_path.to_str().unwrap(),
    ])
    .assert()
    .failure();
    assert_stderr_contains(
        output,
        indoc! {"
            Command: utils generate-interface
            Error: Output path must end in .cairo
        "},
    );
    assert!(!invalid_path.exists());
}

#[test]
fn rejects_legacy_class() {
    let legacy_path = create_file(".cairo");
    fs::remove_file(&legacy_path).unwrap();
    let output = runner(&[
        "utils",
        "generate-interface",
        "--class-hash",
        DEVNET_OZ_CLASS_HASH_CAIRO_0,
        "--url",
        URL,
        legacy_path.to_str().unwrap(),
    ])
    .assert()
    .failure();
    assert_stderr_contains(
        output,
        indoc! {"
            Command: utils generate-interface
            Error: Interface generation is only supported for Sierra contract classes
        "},
    );
    assert!(!legacy_path.exists());
}
