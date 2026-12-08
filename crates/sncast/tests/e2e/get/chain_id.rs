use indoc::{formatdoc, indoc};
use serde_json::json;
use wiremock::matchers::{body_partial_json, method};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::helpers::{constants::URL, runner::runner};
use shared::consts::EXPECTED_RPC_VERSION;
use shared::test_utils::node_url::testnet_node_url_for_version;
use shared::test_utils::output_assert::assert_stdout_contains;

#[tokio::test]
async fn test_pretty_output() {
    let args = vec!["get", "chain-id", "--url", URL];
    let snapbox = runner(&args);

    snapbox.assert().success().stdout_eq(indoc! {"
        Success: Chain ID retrieved

        Chain ID:   0x534e5f5345504f4c4941
        Chain Name: SN_SEPOLIA
    "});
}

#[tokio::test]
async fn test_json_output() {
    let args = vec!["get", "chain-id", "--url", URL, "--json"];
    let snapbox = runner(&args);

    let output = snapbox.assert().success();
    let res: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();

    let expected = json!({
        "command": "get chain-id",
        "type": "response",
        "chain_id": "0x534e5f5345504f4c4941",
        "chain_name": "SN_SEPOLIA",
    });

    assert_eq!(res, expected);
}

async fn mock_server(chain_id: &str) -> MockServer {
    let mock_server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(body_partial_json(json!({"method": "starknet_specVersion"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 1,
            "jsonrpc": "2.0",
            "result": "0.10.0"
        })))
        .mount(&mock_server)
        .await;

    Mock::given(method("POST"))
        .and(body_partial_json(json!({"method": "starknet_chainId"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 1,
            "jsonrpc": "2.0",
            "result": chain_id
        })))
        .mount(&mock_server)
        .await;

    mock_server
}

#[tokio::test]
async fn test_malformed_chain_id() {
    let mock_server = mock_server("0x610062").await;
    let url = mock_server.uri();
    let args = vec!["get", "chain-id", "--url", &url];
    let snapbox = runner(&args);

    snapbox.assert().success().stdout_eq(indoc! {"
        Success: Chain ID retrieved

        Chain ID: 0x610062
    "});
}

#[tokio::test]
async fn test_malformed_chain_id_json() {
    let mock_server = mock_server("0x610062").await;

    let url = mock_server.uri();
    let args = vec!["get", "chain-id", "--url", &url, "--json"];
    let snapbox = runner(&args);

    let output = snapbox.assert().success();
    let res: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();

    let expected = json!({
        "command": "get chain-id",
        "type": "response",
        "chain_id": "0x610062",
    });

    assert_eq!(res, expected);
}

#[tokio::test]
async fn test_0x0() {
    let mock_server = mock_server("0x0").await;
    let url = mock_server.uri();
    let args = vec!["get", "chain-id", "--url", &url];
    let snapbox = runner(&args);

    snapbox.assert().success().stdout_eq(indoc! {"
        Success: Chain ID retrieved

        Chain ID: 0x0
    "});
}

#[tokio::test]
async fn test_0x0_json() {
    let mock_server = mock_server("0x0").await;

    let url = mock_server.uri();
    let args = vec!["get", "chain-id", "--url", &url, "--json"];
    let snapbox = runner(&args);

    let output = snapbox.assert().success();
    let res: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();

    let expected = json!({
        "command": "get chain-id",
        "type": "response",
        "chain_id": "0x0",
    });

    assert_eq!(res, expected);
}

#[tokio::test]
async fn test_non_graphic() {
    let mock_server = mock_server("0xa41").await;
    let url = mock_server.uri();
    let args = vec!["get", "chain-id", "--url", &url];
    let snapbox = runner(&args);

    snapbox.assert().success().stdout_eq(indoc! {"
        Success: Chain ID retrieved

        Chain ID: 0xa41
    "});
}

#[tokio::test]
async fn test_non_graphic_json() {
    let mock_server = mock_server("0xa41").await;

    let url = mock_server.uri();
    let args = vec!["get", "chain-id", "--url", &url, "--json"];
    let snapbox = runner(&args);

    let output = snapbox.assert().success();
    let res: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();

    let expected = json!({
        "command": "get chain-id",
        "type": "response",
        "chain_id": "0xa41",
    });

    assert_eq!(res, expected);
}

#[tokio::test]
async fn test_incompatible_rpc_version_warning() {
    let node_url = testnet_node_url_for_version("v0_9");
    let args = vec!["get", "chain-id", "--url", node_url.as_str()];
    let snapbox = runner(&args);

    let output = snapbox.assert().success();
    println!("{}", String::from_utf8_lossy(&output.get_output().stdout));

    assert_stdout_contains(
        output,
        formatdoc! {r"
            [WARNING] RPC node with the url {node_url} uses incompatible version 0.9.0. Expected version: {EXPECTED_RPC_VERSION}
        "},
    );
}
