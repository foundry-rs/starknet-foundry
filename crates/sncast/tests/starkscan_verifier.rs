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

fn multi_target_project() -> tempfile::TempDir {
    let directory = project();
    let manifest = directory.path().join("Scarb.toml");
    let content = fs::read_to_string(&manifest).unwrap();
    assert_eq!(content.matches("[[target.starknet-contract]]").count(), 1);
    fs::write(
        manifest,
        content.replace(
            "[[target.starknet-contract]]",
            "[[target.starknet-contract]]\nname = \"first\"\n\n[[target.starknet-contract]]\nname = \"selected\"",
        ),
    )
    .unwrap();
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
selected_target=''
selected_artifact=''
selected_module=''
selected_package=''
while [ "$#" -gt 0 ]; do
 case "$1" in
  prepare|submit) action="$1"; shift ;;
  --output) out="$2"; shift 2 ;;
  --archive) archive="$2"; shift 2 ;;
  --target-name) selected_target="$2"; shift 2 ;;
  --artifact-id) selected_artifact="$2"; shift 2 ;;
  --module-path) selected_module="$2"; shift 2 ;;
  --package) selected_package="$2"; shift 2 ;;
  *) shift ;;
 esac
done
if [ "$action" = prepare ]; then
 [ -z "${STARKSCAN_API_KEY:-}" ] || exit 90
 if [ -n "${SNCAST_TEST_EXPECTED_TARGET:-}" ]; then
  [ "$selected_target" = "$SNCAST_TEST_EXPECTED_TARGET" ] || exit 93
  [ "$selected_artifact" = "$SNCAST_TEST_EXPECTED_ARTIFACT" ] || exit 94
  [ "$selected_module" = "$SNCAST_TEST_EXPECTED_MODULE" ] || exit 95
  [ "$selected_package" = 'map' ] || exit 96
 fi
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

#[test_case("first")]
#[test_case("selected")]
#[tokio::test]
async fn multi_target_uses_the_explicit_target_index(target_name: &str) {
    let project = multi_target_project();
    // Build a real two-target project with the pinned Scarb. Expected artifact
    // identity comes from that target's generated index, never a fake record.
    scarb_api::ScarbCommand::new_with_stdio()
        .current_dir(project.path())
        .args(["--profile", "release", "build"])
        .run()
        .unwrap();
    let index: serde_json::Value = serde_json::from_slice(
        &fs::read(project.path().join(format!(
            "target/release/{target_name}.starknet_artifacts.json"
        )))
        .unwrap(),
    )
    .unwrap();
    let selected: Vec<_> = index["contracts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|contract| {
            contract["package_name"] == "map" && contract["module_path"] == "map::Map"
        })
        .collect();
    assert_eq!(selected.len(), 1);
    let artifact_id = selected[0]["id"].as_str().unwrap();
    let client = tempfile::tempdir().unwrap();
    install_fake_client(client.path());
    let rpc = rpc("0x534e5f4d41494e").await;
    let uri = rpc.uri();
    let output = Command::new(env!("CARGO_BIN_EXE_sncast"))
        .args([
            "--scarb-profile",
            "release",
            "verify",
            "--class-hash",
            "0x1",
            "--contract-name",
            "map::Map",
            "--target-name",
            target_name,
            "--verifier",
            "starkscan",
            "--url",
            &uri,
            "--confirm-verification",
        ])
        .env("PATH", client_path(client.path()))
        .env("STARKSCAN_API_KEY", "test-only-not-a-credential")
        .env("SNCAST_TEST_EXPECTED_TARGET", target_name)
        .env("SNCAST_TEST_EXPECTED_ARTIFACT", artifact_id)
        .env("SNCAST_TEST_EXPECTED_MODULE", "map::Map")
        .current_dir(project.path())
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let arguments = fs::read_to_string(client.path().join("arguments")).unwrap();
    assert!(arguments.contains(&format!("--target-name\n{target_name}\n")));
    assert!(arguments.contains(&format!("--artifact-id\n{artifact_id}\n")));
    assert!(arguments.contains("--module-path\nmap::Map\n"));
    assert!(!arguments.contains("test-only-not-a-credential"));
}

#[test_case(None, "select one with --target-name"; "ambiguous")]
#[test_case(Some("missing"), "No Starknet target named 'missing'"; "unknown")]
#[tokio::test]
async fn invalid_target_is_rejected_before_build_or_client(
    target_name: Option<&str>,
    expected_error: &str,
) {
    let project = multi_target_project();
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
        "map::Map",
        "--verifier",
        "starkscan",
        "--url",
        &uri,
        "--confirm-verification",
    ];
    if let Some(target_name) = target_name {
        args.extend(["--target-name", target_name]);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_sncast"))
        .args(args)
        .env("PATH", client_path(client.path()))
        .current_dir(project.path())
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains(expected_error));
    assert!(!client.path().join("arguments").exists());
    for target in ["first", "selected"] {
        assert!(
            !project
                .path()
                .join(format!("target/release/{target}.starknet_artifacts.json"))
                .exists()
        );
    }
    assert!(rpc.received_requests().await.unwrap().is_empty());
}

#[test_case("verify", "voyager")]
#[test_case("verify", "starkloupe")]
#[test_case("declare", "voyager")]
#[test_case("declare", "starkloupe")]
#[tokio::test]
async fn target_name_is_rejected_for_other_verifiers(command: &str, verifier: &str) {
    let project = project();
    let rpc = rpc("0x534e5f4d41494e").await;
    let uri = rpc.uri();
    let mut args = vec![
        command,
        "--contract-name",
        "Map",
        "--verifier",
        verifier,
        "--target-name",
        "map",
        "--url",
        &uri,
        "--confirm-verification",
    ];
    if command == "verify" {
        args.extend(["--class-hash", "0x1"]);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_sncast"))
        .args(args)
        .current_dir(project.path())
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("--target-name applies only to the Starkscan verifier")
    );
    assert!(rpc.received_requests().await.unwrap().is_empty());
}

#[test_case(
    "verify",
    "voyager",
    "--publish-source",
    "--publish-source applies only to the Starkscan verifier"
)]
#[test_case(
    "declare",
    "voyager",
    "--publish-source",
    "--publish-source applies only to the Starkscan verifier"
)]
#[test_case(
    "verify",
    "starkscan",
    "--test-files",
    "--test-files applies only to the Voyager verifier"
)]
#[test_case(
    "declare",
    "starkscan",
    "--test-files",
    "--test-files applies only to the Voyager verifier"
)]
#[tokio::test]
async fn unsupported_verifier_flags_fail_before_rpc_build_or_client(
    command: &str,
    verifier: &str,
    flag: &str,
    expected_error: &str,
) {
    let project = project();
    let client = tempfile::tempdir().unwrap();
    install_fake_client(client.path());
    let scarb = client.path().join("unexpected-scarb");
    fs::write(
        &scarb,
        r#"#!/bin/sh
set -eu
base="$(dirname "$0")"
printf 'unexpected build or metadata call' > "$base/scarb-called"
exit 99
"#,
    )
    .unwrap();
    fs::set_permissions(&scarb, fs::Permissions::from_mode(0o700)).unwrap();
    let rpc = rpc("0x534e5f4d41494e").await;
    let uri = rpc.uri();
    let mut args = vec![
        command,
        "--contract-name",
        "Map",
        "--verifier",
        verifier,
        flag,
        "--url",
        &uri,
        "--confirm-verification",
    ];
    if command == "verify" {
        args.extend(["--class-hash", "0x1"]);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_sncast"))
        .args(args)
        .env("PATH", client_path(client.path()))
        .env("SCARB", &scarb)
        .env_remove("STARKSCAN_API_KEY")
        .env_remove("MEZCAL_API_KEY")
        .current_dir(project.path())
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains(expected_error));
    assert!(rpc.received_requests().await.unwrap().is_empty());
    assert!(!client.path().join("scarb-called").exists());
    assert!(!client.path().join("arguments").exists());
    assert!(
        !project
            .path()
            .join("target/release/map.starknet_artifacts.json")
            .exists()
    );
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
        .env("STARKSCAN_BASE_URL", "https://environment.example.invalid")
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
    assert!(String::from_utf8_lossy(&output.stdout).contains("starkscan --base-url https://api.starkscan.co --chain SN_MAIN verify status vrf_sncast_test"));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("environment.example.invalid"));
    let arguments = fs::read_to_string(client.path().join("arguments")).unwrap();
    assert!(arguments.contains("--base-url\nhttps://api.starkscan.co"));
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
