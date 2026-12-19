use anyhow::{Result, anyhow, ensure};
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
    executable_in_paths(
        name,
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    )
}

fn executable_in_paths(name: &str, paths: impl Iterator<Item = PathBuf>) -> Result<PathBuf> {
    let current = std::env::current_dir()?;
    for directory in paths {
        let candidate = current.join(directory).join(name);
        if !candidate.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if candidate.metadata()?.permissions().mode() & 0o111 == 0 {
                continue;
            }
        }
        // Preserve the executable name: tool-manager multicall shims may use
        // argv[0]. Resolving the final symlink changes the tool being invoked.
        return Ok(candidate);
    }
    Err(anyhow!("Install {name} and make it available on PATH"))
}

pub async fn prepare(
    network: Network,
    workspace_dir: Utf8PathBuf,
    identifier: ContractIdentifier,
    contract_name: &str,
    package_name: Option<String>,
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
    let package = get_package_metadata(&manifest, &package_name)?;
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

#[cfg(all(test, unix))]
mod tests {
    use super::executable_in_paths;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn tool_manager_symlink_keeps_its_invocation_name() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("tool-manager");
        fs::write(&target, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
        symlink(&target, dir.path().join("scarb")).unwrap();
        let selected =
            executable_in_paths("scarb", std::iter::once(dir.path().to_owned())).unwrap();
        assert_eq!(selected, dir.path().join("scarb"));
        assert_ne!(selected, selected.canonicalize().unwrap());
    }

    #[test]
    fn path_search_skips_non_executable_files() {
        let dir = tempfile::tempdir().unwrap();
        assert!(executable_in_paths("scarb", std::iter::once(dir.path().to_owned())).is_err());
        fs::write(dir.path().join("scarb"), "not executable").unwrap();
        fs::set_permissions(dir.path().join("scarb"), fs::Permissions::from_mode(0o600)).unwrap();
        assert!(executable_in_paths("scarb", std::iter::once(dir.path().to_owned())).is_err());
    }
}
