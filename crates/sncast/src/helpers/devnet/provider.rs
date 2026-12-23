use crate::accounts::AccountRecord;
use crate::signers::{PrivateKeySpec, SignerSpec};
use ::serde::{Deserialize, Serialize, de::DeserializeOwned};
use anyhow::{Context, Error, ensure};
use primitive_types::U256;
use reqwest::Client;
use serde_json::json;
use starknet_rust::core::types::{BlockId, PriceUnit};
use starknet_rust::providers::JsonRpcClient;
use starknet_rust::providers::jsonrpc::HttpTransport;
use starknet_types_core::felt::Felt;
use url::Url;

use super::serde::{deserialize_decimal_u256, serialize_u256};

/// A Devnet-RPC client.
#[derive(Debug, Clone)]
pub struct DevnetProvider {
    client: Client,
    pub url: Url,
}

/// All Devnet-RPC methods as listed in the official docs.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum DevnetProviderMethod {
    #[serde(rename = "devnet_getAccountBalance")]
    GetAccountBalance,

    #[serde(rename = "devnet_getConfig")]
    GetConfig,

    #[serde(rename = "devnet_getPredeployedAccounts")]
    GetPredeployedAccounts,

    #[serde(rename = "devnet_mint")]
    Mint,

    #[serde(rename = "devnet_impersonateAccount")]
    ImpersonateAccount,

    #[serde(rename = "devnet_stopImpersonateAccount")]
    StopImpersonateAccount,

    #[serde(rename = "devnet_autoImpersonate")]
    AutoImpersonate,

    #[serde(rename = "devnet_stopAutoImpersonate")]
    StopAutoImpersonate,
}

impl DevnetProvider {
    #[must_use]
    pub fn new(url: &str) -> Self {
        let url = Url::parse(url).expect("Invalid URL");
        Self {
            client: Client::new(),
            url,
        }
    }
}

impl DevnetProvider {
    async fn send_request<P, R>(&self, method: DevnetProviderMethod, params: P) -> anyhow::Result<R>
    where
        P: Serialize + Send + Sync,
        R: DeserializeOwned,
    {
        let res = self
            .client
            .post(self.url.clone())
            .header("Content-Type", "application/json")
            .json(&json!({
                "jsonrpc": "2.0",
                "method": method,
                "params": params,
                "id": 1,
            }))
            .send()
            .await
            .context("Failed to send request")?
            .json::<serde_json::Value>()
            .await
            .context("Failed to parse response")?;

        if let Some(error) = res.get("error") {
            Err(anyhow::anyhow!(error.to_string()))
        } else if let Some(result) = res.get("result") {
            serde_json::from_value(result.clone()).map_err(anyhow::Error::from)
        } else {
            panic!("Malformed RPC response: {res}")
        }
    }

    /// Fetches an account's balance. Devnet defaults to FRI and the latest block.
    pub async fn get_account_balance(
        &self,
        address: Felt,
        unit: Option<PriceUnit>,
        block_id: Option<BlockId>,
    ) -> Result<AccountBalanceResponse, Error> {
        self.send_request(
            DevnetProviderMethod::GetAccountBalance,
            AccountBalanceParams {
                address,
                unit,
                block_id,
            },
        )
        .await
    }

    pub async fn mint(
        &self,
        address: Felt,
        amount: U256,
        unit: Option<PriceUnit>,
    ) -> Result<MintResponse, Error> {
        self.send_request(
            DevnetProviderMethod::Mint,
            MintParams {
                address,
                amount,
                unit,
            },
        )
        .await
    }

    /// Fetches the current Devnet configuration.
    pub async fn get_config(&self) -> Result<Config, Error> {
        self.send_request(DevnetProviderMethod::GetConfig, json!({}))
            .await
    }

    /// Fetches the list of predeployed accounts in Devnet.
    pub async fn get_predeployed_accounts(&self) -> Result<Vec<PredeployedAccount>, Error> {
        self.send_request(DevnetProviderMethod::GetPredeployedAccounts, json!({}))
            .await
    }

    /// Enables impersonation for an account on the fork origin.
    pub async fn impersonate_account(&self, account_address: Felt) -> Result<(), Error> {
        self.send_request::<_, EmptyResponse>(
            DevnetProviderMethod::ImpersonateAccount,
            ImpersonateParams { account_address },
        )
        .await?;
        Ok(())
    }

    /// Stops impersonating the specified account.
    pub async fn stop_impersonate_account(&self, account_address: Felt) -> Result<(), Error> {
        self.send_request::<_, EmptyResponse>(
            DevnetProviderMethod::StopImpersonateAccount,
            ImpersonateParams { account_address },
        )
        .await?;
        Ok(())
    }

    /// Enables automatic impersonation for accounts absent from Devnet's local state.
    pub async fn auto_impersonate(&self) -> Result<(), Error> {
        self.send_request::<_, EmptyResponse>(DevnetProviderMethod::AutoImpersonate, json!({}))
            .await?;
        Ok(())
    }

    /// Disables automatic account impersonation.
    pub async fn stop_auto_impersonate(&self) -> Result<(), Error> {
        self.send_request::<_, EmptyResponse>(DevnetProviderMethod::StopAutoImpersonate, json!({}))
            .await?;
        Ok(())
    }

    /// Ensures the Devnet instance is alive.
    pub async fn ensure_alive(&self) -> Result<(), Error> {
        let is_alive = self
            .client
            .get(format!(
                "{}/is_alive",
                self.url
                    .to_string()
                    .trim_end_matches('/')
                    .replace("/rpc", "")
            ))
            .send()
            .await
            .is_ok_and(|res| res.status().is_success());

        ensure!(
            is_alive,
            "Node at {} is not responding to the Devnet health check (GET `/is_alive`). It may not be a Devnet instance or it may be down.",
            self.url
        );
        Ok(())
    }
}

#[derive(Deserialize)]
struct EmptyResponse {}

#[derive(Serialize)]
struct AccountBalanceParams {
    address: Felt,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<PriceUnit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    block_id: Option<BlockId>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AccountBalanceResponse {
    #[serde(deserialize_with = "deserialize_decimal_u256")]
    pub amount: U256,
    pub unit: PriceUnit,
}

#[derive(Serialize)]
struct MintParams {
    address: Felt,
    #[serde(serialize_with = "serialize_u256")]
    amount: U256,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<PriceUnit>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MintResponse {
    #[serde(deserialize_with = "deserialize_decimal_u256")]
    pub new_balance: U256,
    pub unit: PriceUnit,
    pub tx_hash: Felt,
}

#[derive(Serialize)]
struct ImpersonateParams {
    account_address: Felt,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    pub seed: u32,
    pub account_contract_class_hash: Felt,
    pub total_accounts: u8,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PredeployedAccount {
    pub address: Felt,
    pub private_key: Felt,
    pub public_key: Felt,
}

impl From<&PredeployedAccount> for AccountRecord {
    fn from(predeployed_account: &PredeployedAccount) -> Self {
        Self {
            address: predeployed_account.address,
            public_key: predeployed_account.public_key,
            class_hash: None,
            salt: None,
            deployed: None,
            legacy: None,
            account_type: None,
            signer: SignerSpec::PrivateKey(PrivateKeySpec::new(predeployed_account.private_key)),
        }
    }
}

impl From<DevnetProvider> for JsonRpcClient<HttpTransport> {
    fn from(value: DevnetProvider) -> Self {
        JsonRpcClient::new(HttpTransport::new(value.url))
    }
}
