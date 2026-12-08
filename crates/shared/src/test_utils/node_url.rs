use url::Url;

/// Base URL of the Sepolia testnet node used in tests. Do not use directly — call [`testnet_node_url`].
const TESTNET_NODE_URL: &str = "http://188.34.188.184:7070/rpc/v0_10";

/// URL of the Sepolia testnet RPC node used in tests.
#[must_use]
pub fn testnet_node_url() -> Url {
    Url::parse(TESTNET_NODE_URL).expect("Failed to parse the testnet node URL")
}

/// [`testnet_node_url`] pointing at a specific RPC version,
/// e.g. `v0_9` -> <https://example.com/rpc/v0_9>.
#[must_use]
pub fn testnet_node_url_for_version(version: &str) -> Url {
    let mut url = testnet_node_url();
    url.set_path(&format!("rpc/{version}"));

    url
}
