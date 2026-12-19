//! These command tests use the compiled sncast executable, a fake Starkscan
//! client and explicit loopback RPC. No Devnet or hosted verification is used.
//! Run with the Scarb version pinned in the repository `.tool-versions` (2.22.0).
#![cfg(unix)]

use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use test_case::test_case;
use tokio::process::Command;
use wiremock::matchers::{body_partial_json, method};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn project() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/contracts/map");
    let mut options = fs_extra::dir::CopyOptions::new();
    options.content_only = true;
    fs_extra::dir::copy(source, directory.path(), &options).unwrap();
    directory
}

fn install_fake_client(directory: &Path) {
    let encoder = GzEncoder::new(
        File::create(directory.join("bundle.tar.gz")).unwrap(),
        Compression::default(),
    );
    let mut archive = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o600);
    header.set_size(3);
    header.set_cksum();
    archive
        .append_data(&mut header, "Scarb.toml", &b"abc"[..])
        .unwrap();
    archive.into_inner().unwrap().finish().unwrap();
    let script = directory.join("starkscan");
    fs::write(
        &script,
        r#"#!/bin/sh
set -eu
base="$(dirname "$0")"
if [ "$1" = --version ]; then printf 'starkscan 0.7.2\n'; exit 0; fi
printf '%s\n' "$@" >> "$base/arguments"
action=''
out=''
archive=''
while [ "$#" -gt 0 ]; do
 case "$1" in
  prepare|submit) action="$1"; shift ;;
  --output) out="$2"; shift 2 ;;
  --archive) archive="$2"; shift 2 ;;
  *) shift ;;
 esac
done
if [ "$action" = prepare ]; then
 [ -z "${STARKSCAN_API_KEY:-}" ] || exit 90
 cp "$base/bundle.tar.gz" "$archive"
 printf '{}' > "$out"
 printf '{"ok":true,"data":{"packageWritten":true,"archiveWritten":true}}'
elif [ "$action" = submit ]; then
 [ "${STARKSCAN_API_KEY:-}" = 'test-only-not-a-credential' ] || exit 91
 printf '{"ok":true,"data":{"jobId":"vrf_sncast_test"}}'
else exit 92
fi
"#,
    )
    .unwrap();
    fs::set_permissions(script, fs::Permissions::from_mode(0o700)).unwrap();
}

async fn rpc(chain: &str) -> MockServer {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let server = MockServer::builder().listener(listener).start().await;
    for (name, result) in [
        ("starknet_chainId", chain),
        ("starknet_specVersion", "0.10.0"),
    ] {
        Mock::given(method("POST"))
            .and(body_partial_json(json!({"method":name})))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":result})),
            )
            .mount(&server)
            .await;
    }
    server
}

fn client_path(directory: &Path) -> std::ffi::OsString {
    std::env::join_paths(
        std::iter::once(directory.to_owned()).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )),
    )
    .unwrap()
}

#[test_case(false, "Map")]
#[test_case(true, "Map")]
#[test_case(false, "map::Map")]
#[test_case(true, "map::Map")]
#[tokio::test]
async fn mainnet_uses_exact_selectors_and_explicit_publication(publish: bool, contract_name: &str) {
    let project = project();
    let client = tempfile::tempdir().unwrap();
    install_fake_client(client.path());
    let rpc = rpc("0x534e5f4d41494e").await;
    let uri = rpc.uri();
    let mut args = vec![
        "--scarb-profile",
        "release",
        "verify",
        "--class-hash",
        "0x1",
        "--contract-name",
        contract_name,
        "--verifier",
        "starkscan",
        "--url",
        &uri,
        "--confirm-verification",
    ];
    if publish {
        args.push("--publish-source");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_sncast"))
        .args(&args)
        .env("PATH", client_path(client.path()))
        .env("STARKSCAN_API_KEY", "test-only-not-a-credential")
        .current_dir(project.path())
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("exact verification is pending"));
    let arguments = fs::read_to_string(client.path().join("arguments")).unwrap();
    assert!(arguments.contains("--chain\nSN_MAIN"));
    assert!(arguments.contains("--toolchain-policy-id\nstarkscan-exact-v27"));
    assert!(arguments.contains("--profile\nrelease"));
    assert!(arguments.contains("--source-visibility\nprivate"));
    assert!(!arguments.contains("test-only-not-a-credential"));
    assert_eq!(
        arguments.lines().any(|arg| arg == "--publish-source"),
        publish
    );
    let index = project
        .path()
        .join("target/release/map.starknet_artifacts.json");
    let index: serde_json::Value = serde_json::from_slice(&fs::read(index).unwrap()).unwrap();
    let selected = index["contracts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|contract| contract["contract_name"] == "Map")
        .unwrap();
    for (flag, key) in [("--artifact-id", "id"), ("--module-path", "module_path")] {
        assert!(arguments.contains(&format!("{flag}\n{}", selected[key].as_str().unwrap())));
    }
}

#[tokio::test]
async fn sepolia_is_rejected_before_the_starkscan_client_runs() {
    let project = project();
    let client = tempfile::tempdir().unwrap();
    install_fake_client(client.path());
    let rpc = rpc("0x534e5f5345504f4c4941").await;
    let uri = rpc.uri();
    let output = Command::new(env!("CARGO_BIN_EXE_sncast"))
        .args([
            "--scarb-profile",
            "release",
            "verify",
            "--class-hash",
            "0x1",
            "--contract-name",
            "Map",
            "--verifier",
            "starkscan",
            "--url",
            &uri,
            "--confirm-verification",
        ])
        .env("PATH", client_path(client.path()))
        .current_dir(project.path())
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("Starkscan hosted verification currently supports Mainnet only")
    );
    assert!(!client.path().join("arguments").exists());
}
