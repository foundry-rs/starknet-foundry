use url::Url;

const TESTNET_NODE_URL: &str = "https://rpc.pathfinder.swmansion.com/testnet-sepolia/rpc/v0_10";

/// URL of the Sepolia testnet RPC node used in tests.
#[must_use]
pub fn testnet_node_url() -> Url {
    Url::parse(TESTNET_NODE_URL).expect("Failed to parse the testnet node URL")
}

/// [`testnet_node_url`] pointing at a specific RPC version,
/// e.g. `v0_9` -> <https://example.com/testnet-sepolia/rpc/v0_9>.
#[must_use]
pub fn testnet_node_url_for_version(version: &str) -> Url {
    let mut url = testnet_node_url();
    url.path_segments_mut()
        .expect("Testnet node URL cannot be a base")
        .pop()
        .push(version);

    url
}
