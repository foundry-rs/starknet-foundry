use url::Url;

const TESTNET_NODE_URL: &str = "https://rpc.pathfinder.swmansion.com/testnet-sepolia/rpc/v0_10";

/// Environment variable holding the token that lets CI bypass the node's rate limit.
const PATHFINDER_CI_TOKEN_ENV: &str = "PATHFINDER_CI_TOKEN";

/// URL of the Sepolia testnet RPC node used in tests.
///
/// If `PATHFINDER_CI_TOKEN` is set to a non-empty value, it is appended as the `ci_token`
/// query parameter, which lets the requests skip the node's rate limit.
/// Otherwise (local runs, PRs from forks, Dependabot), the plain URL is returned.
#[must_use]
pub fn testnet_node_url() -> Url {
    let mut url = Url::parse(TESTNET_NODE_URL).expect("Failed to parse the testnet node URL");

    if let Some(token) = ci_token() {
        url.query_pairs_mut().append_pair("ci_token", &token);
    }

    url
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

/// Reads the CI token, treating a missing variable and an empty or whitespace-only value
/// (what `${{ secrets.PATHFINDER_CI_TOKEN }}` evaluates to on PRs from forks) as no token.
fn ci_token() -> Option<String> {
    std::env::var(PATHFINDER_CI_TOKEN_ENV)
        .ok()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
}
