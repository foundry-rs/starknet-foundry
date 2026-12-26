use anyhow::{Result, anyhow, bail, ensure};
use camino::Utf8PathBuf;
use scarb_api::{
    ScarbCommand, artifacts::deserialized::artifacts_for_package, target_dir_for_workspace,
};
use scarb_metadata::PackageMetadata;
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

pub(super) const API_URL: &str = "https://api.starkscan.co";

mod bridge;
pub use bridge::PreparedPackage;
use bridge::{Selection, policy_for_scarb};

fn scarb_executable() -> Result<PathBuf> {
    let command = ScarbCommand::new().command();
    executable_in_paths(
        Path::new(command.get_program()),
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    )
}

fn executable(name: &str) -> Result<PathBuf> {
    executable_in_paths(
        name,
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    )
}

fn executable_in_paths(
    name: impl AsRef<Path>,
    paths: impl Iterator<Item = PathBuf>,
) -> Result<PathBuf> {
    let name = name.as_ref();
    ensure!(!name.as_os_str().is_empty(), "Executable path is empty");
    let current = std::env::current_dir()?;
    let explicit_path = name.is_absolute() || name.components().count() > 1;
    let directories = std::iter::once(PathBuf::new())
        .filter(|_| explicit_path)
        .chain(paths.filter(|_| !explicit_path));
    for directory in directories {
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
    Err(anyhow!(
        "Install {} and make it available on PATH",
        name.display()
    ))
}

/// Keep artifact loading on one explicitly declared target, including the
/// legacy build/load step shared by verify and declare-before-verification.
pub fn package_for_target(
    package: &PackageMetadata,
    target_name: Option<&str>,
) -> Result<PackageMetadata> {
    let names: Vec<_> = package
        .targets
        .iter()
        .filter(|target| target.kind == "starknet-contract")
        .map(|target| target.name.as_str())
        .collect();
    let selected: &str = match (target_name, names.as_slice()) {
        (Some(name), _) => {
            ensure!(
                names.contains(&name),
                "No Starknet target named '{name}' in package '{}'; available targets: {}",
                package.name,
                names.join(", ")
            );
            ensure!(
                names.iter().filter(|candidate| **candidate == name).count() == 1,
                "Starknet target name '{name}' is not unique in package '{}'",
                package.name
            );
            name
        }
        (None, [name]) => name,
        (None, []) => bail!(
            "Package '{}' declares no Starknet contract target",
            package.name
        ),
        (None, _) => bail!(
            "Package '{}' declares multiple Starknet targets ({}); select one with --target-name",
            package.name,
            names.join(", ")
        ),
    };
    let mut selected_package = package.clone();
    selected_package
        .targets
        .retain(|target| target.kind != "starknet-contract" || target.name == selected);
    Ok(selected_package)
}

#[expect(clippy::too_many_arguments)]
pub async fn prepare(
    network: Network,
    workspace_dir: Utf8PathBuf,
    identifier: ContractIdentifier,
    contract_name: &str,
    package_name: Option<String>,
    target_name: Option<&str>,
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
    let package = package_for_target(&package, target_name)?;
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
            scarb: scarb_executable()?,
        },
    )
    .await
}

#[cfg(all(test, unix))]
mod tests {
    use super::{executable_in_paths, scarb_executable};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;
    use std::process::Command;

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

    #[test]
    fn scarb_override_is_used_for_packaging() {
        const TEST_NAME: &str =
            "starknet_commands::verify::starkscan::tests::scarb_override_is_used_for_packaging";
        const EXPECTED: &str = "SNCAST_TEST_SCARB_OVERRIDE_EXPECTED";
        if let Some(expected) = std::env::var_os(EXPECTED) {
            assert_eq!(scarb_executable().unwrap(), PathBuf::from(expected));
            return;
        }

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let chosen = root.join("chosen");
        let fallback = root.join("fallback");
        fs::create_dir(&chosen).unwrap();
        fs::create_dir(&fallback).unwrap();
        for executable in [chosen.join("tool-manager"), fallback.join("scarb")] {
            fs::write(&executable, "#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(executable, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let selected = chosen.join("scarb-override");
        symlink("tool-manager", &selected).unwrap();
        let paths = std::env::join_paths([&chosen, &fallback]).unwrap();
        for (override_value, expected) in [
            (Some(selected.clone()), selected.clone()),
            (
                Some(PathBuf::from("chosen/scarb-override")),
                selected.clone(),
            ),
            (Some(PathBuf::from("scarb-override")), selected.clone()),
            (None, fallback.join("scarb")),
        ] {
            // Each child exercises the actual packaging selector without
            // mutating the test runner's shared environment or running Scarb.
            let mut child = Command::new(std::env::current_exe().unwrap());
            child
                .args(["--exact", TEST_NAME, "--nocapture"])
                .current_dir(&root)
                .env("PATH", &paths)
                .env(EXPECTED, expected);
            if let Some(value) = override_value {
                child.env("SCARB", value);
            } else {
                child.env_remove("SCARB");
            }
            let output = child.output().unwrap();
            assert!(
                output.status.success(),
                "packaging compiler selection failed:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("running 1 test"),
                "the exact child regression was not selected"
            );
        }
    }
}
