use crate::helpers::configuration::{CastConfig, NetworkParams};
use crate::helpers::devnet::detection;
use crate::{Network, get_provider};
use anyhow::{Result, bail};
use clap::Args;
use configuration::Override;
use foundry_ui::UI;
use semver::Version;
use shared::consts::RPC_URL_VERSION;
use shared::verify_and_warn_if_incompatible_rpc_version;
use starknet_rust::providers::{JsonRpcClient, jsonrpc::HttpTransport};
use url::Url;

#[derive(Args, Clone, Debug, Default)]
#[group(required = false, multiple = false)]
pub struct RpcArgs {
    /// RPC provider url address; overrides url from snfoundry.toml
    #[arg(short, long)]
    pub url: Option<Url>,

    /// Use predefined network with a public provider. Note that this option may result in rate limits or other unexpected behavior.
    /// For devnet, attempts to auto-detect running starknet-devnet instance.
    #[arg(long)]
    pub network: Option<Network>,
}

impl RpcArgs {
    pub fn get_network_params(&self, config: &CastConfig) -> Result<NetworkParams> {
        let cli_params = NetworkParams::new(self.url.clone(), self.network)?;

        Ok(config.network_params.clone().override_with(cli_params))
    }

    pub async fn get_provider(
        &self,
        config: &CastConfig,
        ui: &UI,
    ) -> Result<JsonRpcClient<HttpTransport>> {
        let (provider, _) = self.get_provider_with_spec_version(config, ui).await?;
        Ok(provider)
    }

    pub async fn get_provider_with_spec_version(
        &self,
        config: &CastConfig,
        ui: &UI,
    ) -> Result<(JsonRpcClient<HttpTransport>, Version)> {
        let url = self.get_url(config).await?;
        let provider = get_provider(&url)?;

        let spec_version = verify_and_warn_if_incompatible_rpc_version(&provider, url, ui).await?;

        Ok((provider, spec_version))
    }

    pub async fn get_url(&self, config: &CastConfig) -> Result<Url> {
        let effective = self.get_network_params(config)?;

        match (effective.url(), effective.network()) {
            (Some(url), None) => Ok(url.clone()),
            (None, Some(network)) => self.resolve_network_url(&network, config).await,
            _ => bail!("Either `--network` or `--url` must be provided."),
        }
    }

    async fn resolve_network_url(&self, network: &Network, config: &CastConfig) -> Result<Url> {
        if let Some(custom_url) = config.networks.get_url(*network) {
            Ok(custom_url.clone())
        } else {
            network.url(&FreeProvider::semi_random()).await
        }
    }
}

pub enum FreeProvider {
    Zan,
    Pathfinder,
}

impl FreeProvider {
    #[must_use]
    pub fn semi_random() -> Self {
        if rand::random::<bool>() {
            Self::Zan
        } else {
            Self::Pathfinder
        }
    }

    #[must_use]
    pub fn mainnet_rpc(&self) -> Url {
        match self {
            FreeProvider::Zan => Url::parse(&format!(
                "https://api.zan.top/public/starknet-mainnet/rpc/{RPC_URL_VERSION}"
            ))
            .expect("Failed to parse URL"),
            FreeProvider::Pathfinder => Url::parse(&format!(
                "https://rpc.pathfinder.swmansion.com/mainnet/rpc/{RPC_URL_VERSION}"
            ))
            .expect("Failed to parse URL"),
        }
    }

    #[must_use]
    pub fn sepolia_rpc(&self) -> Url {
        match self {
            FreeProvider::Zan => Url::parse(&format!(
                "https://api.zan.top/public/starknet-sepolia/rpc/{RPC_URL_VERSION}"
            ))
            .expect("Failed to parse URL"),
            FreeProvider::Pathfinder => Url::parse(&format!(
                "https://rpc.pathfinder.swmansion.com/testnet-sepolia/rpc/{RPC_URL_VERSION}"
            ))
            .expect("Failed to parse URL"),
        }
    }
}

impl Network {
    pub async fn url(self, provider: &FreeProvider) -> Result<Url> {
        match self {
            Network::Mainnet => Ok(Self::free_mainnet_rpc(provider)),
            Network::Sepolia => Ok(Self::free_sepolia_rpc(provider)),
            Network::Devnet => Self::devnet_rpc(provider).await,
        }
    }

    fn free_mainnet_rpc(provider: &FreeProvider) -> Url {
        provider.mainnet_rpc()
    }

    fn free_sepolia_rpc(provider: &FreeProvider) -> Url {
        provider.sepolia_rpc()
    }

    async fn devnet_rpc(_provider: &FreeProvider) -> Result<Url> {
        detection::detect_devnet_url()
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }
}

#[must_use]
pub fn generate_network_flag(rpc_args: &RpcArgs, config: &CastConfig) -> String {
    if let Some(network) = &rpc_args.network {
        format!("--network {network}")
    } else if let Some(rpc_url) = &rpc_args.url {
        format!("--url {rpc_url}")
    } else if config.network_params.url().is_some() || config.network_params.network().is_some() {
        // Since url or network is defined in config, no need to pass any flag
        String::new()
    } else {
        unreachable!(
            "`--url` or `--network` must be provided or one of url or network field must be set in snfoundry.toml"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use semver::Version;
    use shared::rpc::is_expected_version;
    use starknet_rust::providers::Provider;
    use test_case::test_case;

    async fn assert_expected_spec_version(url: &Url) {
        let provider = get_provider(url).unwrap();
        let spec_version = provider.spec_version().await.unwrap();
        assert!(is_expected_version(&Version::parse(&spec_version).unwrap()));
    }

    #[test_case(FreeProvider::Zan; "zan")]
    #[test_case(FreeProvider::Pathfinder; "pathfinder")]
    #[tokio::test]
    async fn test_mainnet_url_happy_case(provider: FreeProvider) {
        assert_expected_spec_version(&Network::free_mainnet_rpc(&provider)).await;
    }

    #[test_case(FreeProvider::Zan; "zan")]
    #[test_case(FreeProvider::Pathfinder; "pathfinder")]
    #[tokio::test]
    async fn test_sepolia_url_happy_case(provider: FreeProvider) {
        assert_expected_spec_version(&Network::free_sepolia_rpc(&provider)).await;
    }

    #[tokio::test]
    async fn test_custom_network_url_from_config() {
        let mut config = CastConfig::default();
        config.networks.mainnet =
            Some(Url::parse("https://starknet-mainnet.infura.io/v3/custom-api-key").unwrap());
        config.networks.sepolia =
            Some(Url::parse("https://starknet-sepolia.g.alchemy.com/v2/custom-api-key").unwrap());

        let rpc_args = RpcArgs {
            url: None,
            network: Some(Network::Mainnet),
        };

        let url = rpc_args.get_url(&config).await.unwrap();
        assert_eq!(
            url,
            Url::parse("https://starknet-mainnet.infura.io/v3/custom-api-key").unwrap()
        );
    }

    #[tokio::test]
    async fn test_fallback_to_default_network_url() {
        let config = CastConfig::default();

        let rpc_args = RpcArgs {
            url: None,
            network: Some(Network::Mainnet),
        };

        let url = rpc_args.get_url(&config).await.unwrap();
        let expected = [FreeProvider::Zan, FreeProvider::Pathfinder]
            .map(|provider| Network::free_mainnet_rpc(&provider));
        assert!(expected.contains(&url));
    }
}
