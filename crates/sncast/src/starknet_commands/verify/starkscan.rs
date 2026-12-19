use anyhow::{Context, Result, anyhow, ensure};
use camino::Utf8PathBuf;
use scarb_api::{artifacts::deserialized::artifacts_for_package, target_dir_for_workspace};
use sncast::Network;
use sncast::helpers::scarb_utils::{
    get_package_metadata, get_scarb_manifest_for, get_scarb_metadata,
};
use starknet_rust::core::types::{BlockId, BlockTag};
use starknet_rust::providers::{
    Provider,
    jsonrpc::{HttpTransport, JsonRpcClient},
};
use starknet_types_core::felt::Felt;
use std::path::{Path, PathBuf};

use super::explorer::ContractIdentifier;

mod bridge;
pub use bridge::PreparedPackage;
use bridge::{Selection, policy_for_scarb};

fn executable(name: &str) -> Result<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .with_context(|| format!("Install {name} and make it available on PATH"))?
        .canonicalize()
        .with_context(|| format!("Resolve {name} executable"))
}

pub async fn prepare(
    network: Network,
    workspace_dir: Utf8PathBuf,
    identifier: ContractIdentifier,
    contract_name: &str,
    package_name: &Option<String>,
    profile: &str,
    provider: &JsonRpcClient<HttpTransport>,
) -> Result<PreparedPackage> {
    ensure!(
        matches!(network, Network::Mainnet),
        "Starkscan hosted verification currently supports Mainnet only"
    );
    ensure!(
        profile == "release",
        "Starkscan verification requires the release Scarb profile"
    );
    let manifest = get_scarb_manifest_for(&workspace_dir)?;
    let metadata = get_scarb_metadata(&manifest)?;
    let package = get_package_metadata(&manifest, package_name)?;
    let policy = policy_for_scarb(&metadata.app_version_info.version.to_string())?;
    let target_dir = target_dir_for_workspace(&metadata).join(profile);
    let selector = contract_name.strip_prefix("::").unwrap_or(contract_name);
    let mut exact = Vec::new();
    let mut suffix = Vec::new();
    for target in package
        .targets
        .iter()
        .filter(|target| target.kind == "starknet-contract")
    {
        let index = target_dir.join(format!("{}.starknet_artifacts.json", target.name));
        for contract in artifacts_for_package(&index)?.contracts {
            if contract.package_name != package.name {
                continue;
            }
            let item = (target.name.clone(), contract);
            if item.1.module_path == selector {
                exact.push(item);
            } else if item.1.module_path.ends_with(&format!("::{selector}")) {
                suffix.push(item);
            }
        }
    }
    let candidates = if exact.is_empty() { suffix } else { exact };
    ensure!(
        candidates.len() == 1,
        "Select exactly one Starknet contract artifact with --contract-name; found {} matching artifacts",
        candidates.len()
    );
    let (target, contract) = candidates
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("No matching contract artifact"))?;
    let class_hash = match identifier {
        ContractIdentifier::ClassHash { class_hash } => Felt::from_hex(&class_hash)?,
        ContractIdentifier::Address { contract_address } => {
            provider
                .get_class_hash_at(
                    BlockId::Tag(BlockTag::Latest),
                    Felt::from_hex(&contract_address)?,
                )
                .await?
        }
    };
    let source = Path::new(metadata.workspace.root.as_str()).canonicalize()?;
    PreparedPackage::prepare(
        executable("starkscan")?,
        Selection {
            source,
            package: package.name,
            target,
            artifact: contract.id,
            module: contract.module_path,
            class_hash: class_hash.to_fixed_hex_string(),
            policy: policy.to_owned(),
            scarb: executable("scarb")?,
        },
    )
    .await
}
