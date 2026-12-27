# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Forge

#### Added

- JSON support for all `snforge` commands

#### Changed

- Fork cache file names no longer include the query and fragment of the fork URL, so secrets passed as query parameters (e.g. API keys) are not leaked into file names and the same node always maps to the same cache file.
- *BREAKING*: `#[fuzzer]` attribute now emits an error when used on a function without parameters.

### Cast

#### Added

- `--keystore` and `--keystore-password-env` flags for `sncast account create` and `sncast account import` to store an account's private key in an encrypted keystore referenced from the accounts file. Such accounts are then selected by name with `--account`, like any other account. The keystore password is read from the configured environment variable (or `SNCAST_KEYSTORE_PASSWORD` by default), or prompted for in an interactive terminal.
- `sncast account delete --chain-id` for selecting the account's chain, including custom chains.
- `sncast account migrate` command to update the schema of the accounts file to latest version.
- `--skip-if-declared` flag for `sncast declare`. If the class is already declared, the command exits successfully and prints the existing class hash.

#### Changed

- *BREAKING*: `--name` is now required for `sncast account deploy`.
- *BREAKING*: `sncast account list` text output is now grouped by chain ID instead of network, and each JSON account entry includes its `chain_id` instead of `network`. Each entry's signer is now a tagged nested `signer` object (`{ "type": "private_key" | "keystore" | "ledger", ... }`) that replaces the flat `private_key` and `ledger_path` fields; private keys remain hidden (the `signer` object is omitted for private-key accounts) unless `--display-private-keys` is passed.
- Account mutations automatically upgrade legacy accounts files to schema V2 and save the original as a `.v1.bak` file.
- *BREAKING*: `sncast show-config` reports canonical chain IDs (`SN_MAIN` and `SN_SEPOLIA`) instead of legacy network aliases.
- `sncast account delete --network-name` is deprecated in favor of `--chain-id`. Legacy aliases are normalized to chain IDs; custom identifiers must be valid Starknet chain IDs.
- `sncast verify` and `sncast declare --verifier ...` now require `--confirm-verification` if `--json` is provided.
- `sncast verify` and `sncast declare --verifier ...` now prints which files will be uploaded as a single notification in `--json` mode.
- Updated format of block explorer links in json format and cosmetic changes in human readable format.

#### Removed

- *BREAKING*: Global `--keystore` (`-k`) flag and `keystore` field in `snfoundry.toml`. Starkli-style account files are no longer supported; use `sncast account import --keystore` to add an existing keystore to the accounts file instead.
- *BREAKING*: `KEYSTORE_PASSWORD` and `CREATE_KEYSTORE_PASSWORD` environment variables. Use `SNCAST_KEYSTORE_PASSWORD` or `--keystore-password-env` instead.

#### Fixed

- Felt values that do not fit in felt252 (absolute value of at least the field prime) in `--calldata`, `--constructor-calldata`, contract addresses, class hashes, `snfoundry.toml` aliases, multicall inputs, `--max-fee` and proof facts files are now rejected instead of being silently reduced modulo the prime.
- `u96` values above `2^96 - 1` are now rejected before being serialized into calldata.
- Double quotes and backslashes inside `ByteArray` values are now escaped when calldata or outputs are shown in Cairo-like form.

## [0.65.0] - 2026-11-27

### Forge

#### Added

- A test function may now declare a return type that does not implement `Default`.

#### Changed

- Minimal recommended `Scarb` version is now `2.20.1` (updated from `2.18.0`).

#### Fixed

- `read_txt` and the `var` cheatcode now return a parse error instead of panicking when a value is a lone `'` or `"`.
- Failed library call no longer replaces the calling contract's class hash with the library's class hash in reverted calls.
- `snforge clean trace` now removes the `snfoundry_trace` directory of every package in a workspace, not only the one in the workspace root.
- Backtraces no longer drop stack frames or report unrelated functions, caused by an off-by-one when mapping a program counter to a Sierra statement.
- Config attributes (e.g. `#[should_panic]`, `#[available_gas]`) placed before `#[fuzzer]` are now also applied to explicit `#[test_case]`s.

### Cast

#### Added

- `get tx-trace` command to get the execution trace of a transaction.
- `--verifier` flag for `sncast declare` to verify the contract after declaration. It can be combined with `--test-files` and `--confirm-verification` in the same way as in `sncast verify`
- `get class` command to get the contract class definition associated with the given class hash or class address.
- `get storage` command to get a value from contract's storage.
- `alias add` command to create aliases.

#### Changed

- `sncast account delete` confirmation prompt now defaults to "No".
- *BREAKING*: `sncast verify` no longer accepts both `--url` and `--network` flags.
- Cosmetic improvement: section headings in `get state-update`, `get block` and `ledger sign-hash` output are now bold, and `ledger sign-hash` prints `Hash signature` without a trailing colon.
- *BREAKING*: `sncast account list` text output is now grouped by network, and its JSON output is now `{ "accounts_file", "accounts": [...] }`, where each account entry includes its `network` and `name`.
- `sncast completions` along with `--json` flag will result with an error.

#### Fixed

- `sncast verify` confirmation prompt now correctly defaults to "Yes".
- `sncast account list` no longer hides accounts that share a name with an account on a different network.
- `sncast account list --json` now reports `"command": "account list"` instead of `"account delete"`.
- `sncast account list` now reports an error for a malformed accounts file instead of printing that no accounts were found.
- Formatting a `u384` value no longer panics.

## [0.64.1] - 2026-10-06

### Cast

#### Added

- `sncast get chain-id` command for fetching network's chain id.
- `sncast get syncing` command for fetching node's syncing status.

#### Changed

- Invalid Cairo-like calldata now reports missing and unexpected positional arguments, alongside the provided arguments and expected argument names and types.
- Error message for a struct constructor invocation whose fields do not match the ABI now lists the expected fields (with their types) along with the provided fields.

#### Fixed

- Invalid tuple lengths in Cairo-like calldata now produce a data transformer error instead of failing during contract execution.

## [0.64.0] - 2026-09-16

### Forge

#### Added

- Possibility to set an L2 gas limit via unnamed argument `#[available_gas(...)]`, equivalent to `#[available_gas(l2_gas: ...)]`.
- `CACHEDIR.TAG` file is now created in the cache directory.
- CASM compilation results are now cached between `snforge test` runs.
- Support for Starknet v0.14.4

#### Fixed

- Raw Sierra tests now use compiler-inferred function costs as their initial gas budget, allowing correct gas refunds beyond the contract entry-point precharge.
- `assert_emitted` and `assert_not_emitted` now display decoded expected events and their emitting contract in failure messages.

### Cast

#### Added

- Allow resource bounds and tip settings under `fee-params` field in `snfoundry.toml` for transaction-sending commands.
- CASM compilation results are now cached between relevant `sncast` commands.

#### Changed

- `--json` flag is now global, and can be passed to any subcommand.
- `sncast verify --verifier walnut` has been replaced by `sncast verify --verifier starkloupe`, following Walnut's migration to Starkloupe ([app.starkloupe.co](https://app.starkloupe.co))

## [0.63.0] - 2026-08-05

### Forge

#### Added

- `declare!` macro for declaring contracts using Cairo paths. Read more [here](https://foundry-rs.github.io/starknet-foundry/appendix/snforge-library/declare_macro.html).
- Debugging traces now display the class hash for forked contracts.
- `declare_from_file` function for declaring contracts from Sierra contract class JSON files. Read more [here](https://foundry-rs.github.io/starknet-foundry/appendix/snforge-library/declare_from_file.html).

#### Changed

- `Actual` and `Expected` panic data in the `#[should_panic]` mismatch message now labels rendered values inline, making it clear whether each value is a `ByteArray` or a `felt252`.
- Minimal recommended `Scarb` version is now `2.18.0` (updated from `2.17.0`)
- Re-enabled the `add-types-debug-info = true` requirement for `--launch-debugger` on Scarb `>= 2.20.0`

#### Fixed

- Malformed byte array panic data (e.g. an untrusted words length) no longer causes a crash when matching `#[should_panic]` expected data. Additionally, invalid byte array serializations (e.g. bad `pending_word_len`) are now rejected instead of rendered as a corrupted string.

### Cast

#### Added

- `--contract-address` flag to `get balance` command, allowing to check balance for any contract, not only accounts
- `get state-update` command that fetches the state update for a given block
- Optional `--private-key` and `--private-key-file` in `account create` command to allow specifying a private key for the newly created account

#### Changed

- `sncast show-config` now displays network URL overrides specified under `[sncast.<profile>.networks]`.

#### Fixed

- Re-enabled `StarkScan` as a supported `block-explorer` option (currently available only for `mainnet`).
- `get balance` command for undeployed accounts

#### Removed

- Cairo deployment scripts (`sncast script` command and `sncast_std` library).
- Deprecated top-level `sncast tx-status` and `sncast balance` commands. Use `sncast get tx-status` and `sncast get balance` instead.

## [0.62.1] - 2026-07-03

### Forge

#### Added

- Full support for Starknet v0.14.3
- Support for `sha512_process_block` syscall

#### Changed

- Minimal recommended `Scarb` version is now `2.17.0` (updated from `2.16.1`)
- Temporarily disabled the `add-types-debug-info = true` requirement for `--launch-debugger` on Scarb `>= 2.19.0` due to compile errors.

#### Fixed

- Fixed a performance regression from the previous version that could cause slowdowns during tests execution with debugging trace or gas report enabled

## [0.62.0] - 2026-06-25

### Forge

#### Added

- Support for structs, enums, tuples, arrays and spans in [live debugging]((https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/debugging.html#live-debugging))
⚠️ These features work best with Scarb >= 2.19.0 and `[cairo] add-types-debug-info = true` config (or equivalent) in Scarb.toml.
You may still use other Scarb versions but names of structs, enums, their fields and variants will not be available.

- Backtrace support for panics that originate directly in a test function body, not only inside called contracts. Read more [here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/debugging.html#backtrace).

#### Changed

- Backtrace output format: a single `stack backtrace:` header now groups frames by contract or test. Read more [here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/debugging.html#backtrace).

#### Fixed

- Debugging trace is now correctly displayed for predeployed contracts (STRK, ETH) in non-fork tests.
- `snforge_std::declare` now fails with a clear, deterministic error when a contract name resolves to multiple contracts, instead of non-deterministically selecting one of them. The module tree path (e.g. `my_package::module::MyContract` or `module::MyContract`) can now be passed to `declare` to disambiguate contracts that share a name.
- Fixed `#[should_panic(expected: (...))]` matching for panic data containing byte array values inside tuples.

### Cast

#### Added

- Aliases in `snfoundry.toml`. Read more [here](https://foundry-rs.github.io/starknet-foundry/appendix/snfoundry-toml.html#sncastprofile-namealiases).
- `@alias` syntax for felt arguments in `sncast call`, `invoke`, `deploy`, `declare-from`, `account create`, `account import`, `get balance`, `get nonce`, `get class-hash-at`, `verify`, `utils serialize`, `utils contract-address`, `multicall execute`, and `multicall run`. Read more [here](https://foundry-rs.github.io/starknet-foundry/starknet/aliases.html).
- `sncast alias list` command for listing aliases. Read more [here](https://foundry-rs.github.io/starknet-foundry/appendix/sncast/alias/list.html).
- `sncast config-path` for printing the paths to the local and global `snfoundry.toml` config files. Read more [here](https://foundry-rs.github.io/starknet-foundry/appendix/sncast/config_path.html).
- `sncast get block` command for fetching a block with transactions
- `--sierra-file` flag to `sncast utils class-hash` for calculating the class hash directly from an already compiled Sierra contract class file.
- `--contract-name` flag now accepts absolute/partial module tree paths (e.g. `hello_sncast::contracts::HelloSncast` or `contracts::HelloSncast`).

#### Changed

- Unknown keys in `snfoundry.toml` (`[sncast.<profile>]`, `[sncast.<profile>.networks]`, `wait-params`) now emit a warning and are ignored instead of causing a hard error, so configs can be shared across `sncast` versions. Read more in [configuration](https://foundry-rs.github.io/starknet-foundry/projects/configuration.html).
- `sncast account import/deploy` interactive "make default account" prompt now emits a warning when global `snfoundry.toml` cannot be accessed/created.
- `sncast multicall run` TOML `inputs` now always require the `@` prefix for step id references. Bare step ids no longer resolve. Migration: update entries to new format (e.g. `"map"`->`"@map"`). Read more [here](https://foundry-rs.github.io/starknet-foundry/starknet/multicall.html#using-id-references).
- `sncast get nonce` now displays the nonce in decimal instead of hexadecimal.

#### Fixed

- Devnet accounts (`devnet-<i>`) no longer require the default accounts file to exist.
- Commands that use `--contract-name` now return an error when multiple contracts with the same name are found in the compiled artifacts, instead of non-deterministically selecting one of them.

## [0.61.0] - 2026-05-26

### Forge

#### Added

- `#[should_panic(expected: (...))]` now supports regular strings inside mixed tuples, alongside short strings and numbers.
- `#[derive(Fuzzable)]` macro that automatically generates `Fuzzable` trait implementations for structs and enums
- `SNFOUNDRY_CACHE` environment variable to allow to specify a custom cache directory
- Contract debug traces now include emitted Starknet events via the `events` trace component and `detailed` trace verbosity, rendering ABI-decodable events in a struct-like format.

#### Changed

- `snforge_scarb_plugin` diagnostics for named-argument kind violations now include both possible values and invalid arguments found.
- `snforge test --exact` now reports the exact number of filtered-out tests in summaries instead of `other`.
- Minimal required `Scarb` version is now `2.13.1` (updated from `2.12.0`).
- Fix `verify` command prompt behavior to correctly interpret empty input as "yes" for (Y/n) confirmation

#### Fixed

- Bug in forge debugging and `--gas-report` that caused panic in case of a call to non-existent selector
- `snforge test` now fails fast and explicitly when `[cairo] enable-gas = false`. Read more in [`Scarb.toml` reference](https://foundry-rs.github.io/starknet-foundry/appendix/scarb-toml.html#enable-gas).
- `#[test]` macro now expands correctly in `snforge_scarb_plugin` for cases involving block expressions (e.g. function code starting with `[`)
- `tracked_resource` field from `Scarb.toml` is now taken into account when running `snforge test`

#### Removed

- The deprecated `snforge clean-cache` command. Use `snforge clean cache` instead

### Cast

#### Added

- `--no-abi` flag for `declare`, `declare-from`, and `deploy`, erasing the ABI before class declaration.
- `sncast get spec-version` command that returns the version of the Starknet JSON-RPC specification used by the node
- `sncast get tx-receipt` (alias: `get transaction-receipt`) command that returns the receipt of a transaction

#### Fixed

- `sncast completions` no longer fails due to invalid local or global `snfoundry.toml` config.
- Non-panic errors no longer bypass foundry UI. `--json` now works for user-facing errors where plain text was printed before (excluding clap arg-parsing errors).
- Build failures now return command errors instead of panicking.
- In command errors, `command` field now universally displays a full command path (`get tx-status`, `account import`) (previously in some cases, only top-level command name was shown, e.g. `get`, `account`).
- `sncast account deploy` now correctly writes deployed address to keystore account file.
- `sncast declare` now correctly includes `--keystore` flag in the suggested deploy command when keystore is used.

#### Removed

- `argent` option for `--type` flag in `account create` and `account import` commands. Use `ready` instead. Old account files with `"type": "argent"` are still loaded correctly.

## [0.60.0] - 2026-04-27

### Forge

#### Added

- `--launch-debugger` flag that allows launching a test in debug mode using `cairo-debugger` crate. Read more [here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/debugging.html#live-debugging)

#### Changed

- Updated predeployed ETH and STRK token contracts, matching Starknet `v0.14.2` token event changes from SNIP-13
- Minimal recommended `Scarb` version is now `2.16.1` (updated from `2.14.0`)

#### Fixed

- Validation of Scarb's compiler config now properly takes into account `[cairo]` section and keys without `unstable-` prefix

### Cast

#### Added

- `contract-address` command to `sncast utils`, which calculates the contract address
- Aliases `sncast get transaction` and `sncast get transaction-status` for `get tx` and `get tx-status`.
- Support for serialization of corelib `Option` and `Result`, values passed via `--arguments`
- `--dry-run` and `--detailed` flags for all transaction commands, allowing users to validate transaction logic and estimate fees without submitting to the network
- Config setting for Scarb profile, as `scarb-profile` field in `snfoundry.toml`, and `--scarb-profile` cli flag


#### Changed

- In JSON output for `sncast utils` commands, the `"command"` field now includes the `utils` prefix (e.g. `"serialize"` -> `"utils serialize"`).
- Reworked profile layering in `snfoundry.toml`: `[sncast.default]` is always the base layer, and global-only profiles can work without a local config. Read more [here](https://foundry-rs.github.io/starknet-foundry/projects/configuration.html#interaction-between-local-and-global-profiles).
- Improved `snfoundry.toml` config error reporting.
- `--profile` now only determines `snfoundry.toml` profile. For Scarb profile, use `--scarb-profile` flag or `scarb-profile` from `snfoundry.toml` instead. Defaults to `release` if unspecified.

#### Fixed

- `sncast verify` now uses the configured network or infers it from the RPC chain ID when `--network` is omitted.
- `sncast` now returns non-zero exit code when a command fails.
- Invalid `snfoundry.toml` configs now fail with errors instead of being silently ignored.
- Panics in config validation. Errors are now properly propagated and reported.
- `sncast show-config` quietly ignoring provider errors

## [0.59.0] - 2026-04-10

### Forge

#### Added

- Cheats for transaction info `proof_facts`

#### Changed

- Updated execution to reflect Starknet `v0.14.2`, specifically the storage gas price changes (see [SNIP-37](https://community.starknet.io/t/snip-37-revisit-storage-access-cost/116143) for more details)

### Cast

#### Added

- `sncast get tx` command to get transaction details by hash.
- `sncast utils selector` command to calculate entrypoint selector (`sn_keccak`) from function name.
- `sncast get class-hash-at` command to get the class hash of a contract at a given address.
- `--with-proof-facts` flag for `sncast get tx` to include proof facts in tx response. Read more [here](https://community.starknet.io/t/snip-36-in-protocol-proof-verification/116123l).
- `--proof-file` and `--proof-facts-file` flags for `sncast invoke` to attach proof data from files.

## [0.58.1] - 2026-03-31

### Forge

#### Fixed

- Bug with using cheats in library calls

### Cast

#### Added

- `--nonce` flag to `sncast multicall run`

## [0.58.0] - 2026-03-18

### Forge

#### Added
- `--max-threads` flag to control the maximum number of threads used for test execution
- `optimize-inlining` subcommand, which performs a brute-force search of the optimal `inlining-strategy` threshold for the project over user defined benchmark

#### Fixed

- Bug with invalid function name mappings for functions with `#[test]` attribute
- `--exit-first` flag now correctly stops execution for all packages when tests are run in a workspace

### Cast

#### Added

- Support for Ledger hardware wallet as a transaction signer
- `sncast get nonce` command to get the nonce of a contract
- `sncast multicall execute`, which allows to pass calls directly as CLI arguments. Read more [here](https://foundry-rs.github.io/starknet-foundry/starknet/multicall.html#multicall-with-cli-arguments)

#### Changed

- `sncast balance` and `sncast tx-status` commands have been moved under `sncast get` subcommand (`sncast get balance`, `sncast get tx-status`). The old commands still work, but will be removed in the future.
- Referencing an id in multicall configuration files now requires the `@` prefix.

## [0.57.0] - 2026-02-24

### Forge

#### Added

- Partitioned test execution with `--partition <INDEX>/<TOTAL>` flag. Read more [here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/tests-partitioning.html)

#### Changed

- Minimal recommended `Scarb` version is now `2.14.0` (updated from `2.13.1`)
- In case of a test failure, generic `ENTRYPOINT_FAILED` errors are now included in the panic data

#### Fixed

- State modified by failed contract calls executed within the test function is now correctly reverted
- `--exact` flag now requires `--test-filter` to be non-empty

### Cast

#### Added

- `--sierra-file` flag to `sncast declare-from` to allow declaring contract from a local Sierra file.

#### Removed

- Due to termination of starkscan.co, `StarkScan` option for `block-explorer` field in `snfoundry.toml` was removed. For a full list of supported block explorer services, see the [block explorer documentation](https://foundry-rs.github.io/starknet-foundry/appendix/snfoundry-toml.html#block-explorer)

## [0.56.0] - 2026-02-03

### Forge

#### Removed

- Support for Scarb versions < 2.12.0. `snforge` now requires Scarb 2.12.0 or newer
- The deprecated `snforge_scarb_plugin_deprecated`
- The deprecated `snforge_std_deprecated`

#### Changed

- `--detailed-resources` output now includes all gas-related resources
- `deploy` and `deploy_at` methods on `ContractClass` instance now allow constructor errors to be caught instead of failing immediately. This change diverges from the behavior of the `deploy_syscall` on the network, where such errors cannot be caught.
- Template created by `snforge new --template erc20-contract` now uses `openzeppelin_token` version `3.0.0` (updated from `1.0.0`). This template requires Scarb version >= `2.15.1`.

## [0.55.0] - 2026-01-13

### Forge

#### Changed

- Minimal recommended `Scarb` version is now `2.13.1` (updated from `2.12.2`)
- `snforge_scarb_plugin` now emits an error if unexpected named args are passed to `#[available_gas]`, `#[fork]`, `#[fuzzer]`, `#[should_panic]` and `#[test_case]` attributes

#### Fixed

- Byte arrays containing non-printable characters are now displayed correctly in fuzz test output

### Cast

#### Added

- `network` field can now be configured in `snfoundry.toml`

#### Changed

- `--network` flag can be used with `--add-profile` flag

#### Fixed

- `sncast balance` command now correctly displays token unit instead of token for `eth` and `strk`

## [0.55.0-rc.0] - 2025-12-18

### Forge

#### Changed

- Minimal recommended `Scarb` version is now `2.12.2` (updated from `2.11.4`)

#### Fixed

- Signature generation now enforces the low-s rule
- Fixed a bug that caused a slowdown in test execution
- Panic that occurred in debug trace and gas report when using mock calls

#### Removed

- The deprecated `snforge completion`. Use `snforge completions` instead.

### Cast

#### Changed

- Error message for already declared contracts now includes the class hash

#### Fixed

- When using `account create` or `account import` commands without specifying `--network` or `--url`, url from snfoundry.toml is now used correctly (if present)
- Fixed account's balance value from `sncast balance` command

#### Removed

- The deprecated `sncast completion`. Use `sncast completions` instead.

## [0.54.0] - 2025-12-09

### Forge

#### Added

- `get_current_vm_step` function to get the current step during test execution. For more see [docs](https://foundry-rs.github.io/starknet-foundry/snforge-library/testing/get_current_vm_step.html)

#### Fixed

- Cheatcodes are now reflected in called contract, when directly using a library call from test code
- Oracles are fully supported for Scarb versions >= 2.13.1. Bugs related to oracles' output handling have been fixed.
  Removed the `--experimental-oracles` flag.`
- Fixed a bug that caused failure data to be displayed twice

### Cast

#### Added

- `type` field to most responses when using `--json` output format.

#### Changed

- `sncast script init` now longer adds `cairo_test` as dependency in `Scarb.toml`
- Replaced the free RPC provider to Zan
- The supported RPC version is now 0.10.0

#### Fixed

- Restored missing `command` missing from some responses when using `--json` output format.
- When deploying account with `--keystore` flag `sncast` now longer ask two times for password

## [0.53.0] - 2025-11-24

### Cast

#### Changed

- Hash function used when declaring contracts is selected based on the Starknet version

## [0.53.0-rc.0] - 2025-11-18

### Forge

#### Added

- `--gas-report` flag to display a table of L2 gas breakdown for each contract and selector

### Cast

#### Changed

- The supported RPC version is now 0.10.0-rc.1

## [0.52.0] - 2025-11-05

### Forge

#### Changed

- Gas values in fuzzing test output are now displayed as whole numbers without fractional parts
- Minimal recommended `Scarb` version is now `2.11.4` (updated from `2.10.1`)

#### Fixed

- A bug that prevented the `#[test_case]` attribute from being used on its own with cheatcodes

### Cast

#### Added

- Possibility to configure urls of predefined networks used by `--network` flag via `sncast` profile in `snfoundry.toml`

## [0.51.2] - 2025-10-31

### Cast

#### Changed

- Replaced the free RPC provider used.

## [0.51.1] - 2025-10-23

### Forge

#### Fixed

- A bug that caused `meta_tx_v0` to panic when tracked resources are Sierra gas.

## [0.51.0] - 2025-10-21

### Forge

#### Added

- `Fuzzable` trait implementations for `bool` and `ContractAddress`
- Type aliases for `StarkCurveKeyPair`, `Secp256k1CurveKeyPair`, `Secp256r1CurveKeyPair`
- Option to display L2 gas for each call in the debugging trace

#### Changed

- Updated the error message returned when calling a nonexistent method on a contract to better align with the format used by the network
- The default tracked resource is now Sierra gas, so gas reporting results may differ compared to previous versions. For more information refer to the [documentation](https://foundry-rs.github.io/starknet-foundry/testing/gas-and-resource-estimation.html)
- When using the `--detailed-resources` flag, the used Sierra gas key is now shown as `sierra gas` instead of `sierra_gas_consumption`

### Cast

#### Added

- Debug logging for `sncast` commands that can be enabled by setting `SNCAST_LOG` env variable.
- `sncast declare` command now outputs a ready-to-use deployment command after successful declaration.
- Possibility to use [`starknet-devnet`](https://github.com/0xSpaceShard/starknet-devnet) predeployed accounts directly in `sncast` without needing to import them. They are available under specific names - `devnet-1`, `devnet-2`, ..., `devnet-<N>`. Read more [here](https://foundry-rs.github.io/starknet-foundry/starknet/integration_with_devnet.html#predeployed-accounts)
- Support for `--network devnet` flag that attempts to auto-detect running `starknet-devnet` instance and connect to it.
- Support for automatically declaring the contract when running `sncast deploy`, by providing `--contract-name` flag instead of `--class-hash`.
- `sncast balance` command to fetch the balance of an account for a specified token.

#### Fixed

- `sncast declare` now shows a correct error message when contract is already declared.

## [0.50.0] - 2025-09-29

### Forge

#### Added

- `#[test_case]` attribute for parameterized testing. Read more [here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/parametrized-testing.html)

#### Changed

- Minimal supported `Scarb` version is now `2.10.0` (updated from `2.9.1`)
- Minimal supported `snforge_std` and `snforge_std_deprecated` version is now `0.50.0`
- `deploy` and `deploy_at` methods on `ContractClass` instance now fail immediately upon encountering an error, preventing the error from being caught. This change aligns with the behavior of the `deploy_syscall` on the network

#### Fixed

- [`core::testing::get_available_gas`](https://docs.starknet.io/build/corelib/core-testing-get_available_gas) now works correctly in snforge tests

#### Removed

- Possibility to use `#[available_gas]` with unnamed argument. Use named arguments instead, e.g. `#[available_gas(l2_gas: 5)]`.
- The deprecated command `snforge init`. Use `snforge new` to initialize new `Forge` projects

### Cast

#### Added

- `sncast declare-from` command to declare a contract by fetching it from a different Starknet instance

## [0.49.0] - 2025-09-03

### Forge

#### Added

- Support for `meta_tx_v0` syscall with cheatcode compatibility
- `snforge` now supports [oracles](https://docs.swmansion.com/cairo-oracle/) with `--experimental-oracles` flag.
- `--trace-components` flag to allow selecting which components of the trace to do display. Read more [here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/debugging.html#trace-components)

### Cast

#### Added

- `--test-files` flag to `verify` command to include test files under src/ for verification (only applies to voyager)
- `--tip` flag to `invoke`, `declare`, `deploy`, `multicall run` and `account deploy` commands to set the transaction tip
- `--estimate-tip` flag which automatically adds an estimated tip to the transaction. The tip is calculated based on the current network conditions and added to the transaction fee
- `utils class-hash` command to calculate the class hash for a contract

#### Changed

- The supported RPC version is now 0.9.0
- [New UDC](https://starkscan.co/contract/0x02ceed65a4bd731034c01113685c831b01c15d7d432f71afb1cf1634b53a2125) is now used during deployment

## [0.48.1] - 2025-08-14

### Forge

#### Fixed

- A bug that caused `#[fuzzer]` attribute to fail when used with generic structs

## [0.48.0] - 2025-08-05

### Forge

#### Added

- `snforge_std` is now compatible with Scarb procedural macros V2. Migration is required if using Scarb versions before `2.12.0`. See [migration guide](https://foundry-rs.github.io/starknet-foundry/getting-started/0-47-0-migration-guide.html).

#### Changed

- If using a Scarb version before `2.10.0` or not using `allow-prebuild-plugins`, the minimal required rust version to run `snforge` is now `1.87.0`

### Cast

#### Fixed

- Block explorer links are now hidden by default when using [`starknet-devnet`](https://github.com/0xSpaceShard/starknet-devnet). Set `SNCAST_FORCE_SHOW_EXPLORER_LINKS=1` env variable to display them.

## [0.47.0] - 2025-07-28

### Forge

#### Added

- `interact_with_state` cheatcode to enable effective use of `contract_state_for_testing` in snforge tests
- Support for using [Scarb profiles](https://docs.swmansion.com/scarb/docs/reference/profiles.html) with `snforge test`, allowing to pass the same profile flags as in Scarb (`--release`, `--dev`, `--profile`) to build artifacts using a specific profile

#### Deprecated

- The `snforge completion` command. Use `snforge completions` instead

#### Fixed

- Passing a cheatcode span of 0 was incorrectly treated as `CheatSpan::Indefinite`. This is now resolved by making `CheatSpan::TargetCalls` accept `NonZero<usize>` instead of just `usize` in `snforge_std`.

### Cast

#### Added

- `ready` option for `--type` flag in `account create` and `account import` commands (Argent wallet has rebranded as Ready)

#### Changed

- Braavos accounts with all class hashes are now supported

#### Deprecated

- `argent` option for `--type` flag in `account create` and `account import` commands. Use `ready` instead
- The `sncast completion` command. Use `sncast completions` instead

## [0.46.0] - 2025-07-09

### Forge

#### Added

- Total test summary when running tests across multiple packages (for example when running `snforge test --workspace`)

#### Fixed

- Bug where syscall execution resources from nested calls were being calculated twice

### Cast

#### Added

- `sncast utils serialize` command to serialize Cairo expressions into calldata
- `sncast verify` now supports verifying against [voyager](https://voyager.online/) block explorer.

#### Changed

- Improved commands output readability with colors and simplified layout.
- `sncast verify` no longer defaults to using walnut.

#### Fixed

- Bug where `account create` raised an error if no `--name` was provided and the file specified by `--accounts-file` was empty

#### Removed

- `--int-format` and `--hex-format`, all values are displayed with default format

## [0.45.0] - 2025-06-16

### Forge

#### Added
- ETH token is now pre-deployed by default in every test, and `Token::ETH` was added to `snforge_std`
- `--skip` flag to allow excluding any test whose name contains the provided string

#### Changed
- Updated output format for `--exit-first` flag. Tests skipped due to preceding failures are no longer displayed in the summary. Alternative information is shown when applicable.
- `storage address` was renamed to `contract address` in the output of `--trace-verbosity`

#### Fixed

- bug that caused `--trace-verbosity` to panic in fork tests
- fixed a bug in tests where resources used in nested calls were counted multiple times, leading to overestimated gas and resource usage

#### Removed

- Windows support. For details on migration, see the WSL [installation guide](https://foundry-rs.github.io/starknet-foundry/getting-started/installation.html#linux-and-macos).

### Cast

#### Fixed

- bug where `account create` raised an error if the file specified by `--accounts-file` was empty

#### Removed

- Windows support. For details on migration, see the WSL [installation guide](https://foundry-rs.github.io/starknet-foundry/getting-started/installation.html#linux-and-macos).

## [0.44.0] - 2025-05-26

### Forge

#### Changed

- Minimal supported `snforge_std` version is 0.44.0
- Changed the code generated by `snforge_std`'s `#[test]` attribute

#### Fixed

- "invalid syscall selector" error appearing when using arithmetic circuits
- Bug that caused incorrect gas tracking for contracts using Sierra version less than `1.7.0` when `sierra-gas` was passed as the `tracked-resource`

### Cast

#### Added

- Displaying the path of the config file when adding a new profile

#### Changed

- OpenZeppelin account updated to v1.0.0 [preset](https://docs.openzeppelin.com/contracts-cairo/1.0.0/api/account#AccountUpgradeable)
- Restored support for Braavos accounts
- Accounts created with `--type braavos` use updated v1.2.0 class hash
- Output of `sncast account create` is now clearer; the estimated fee is displayed in both STRK and FRI.
- Renamed the field `max_fee` to `estimated_fee` in the `sncast account create` output.

## [0.43.1] - 2025-05-16

### Cast

#### Removed

- Broken Voyager RPC provider

## [0.43.0] - 2025-05-09

### Forge

#### Added

- `set_balance` cheatcode for setting an ERC20 token balance for specified contract address. The STRK token is now pre-deployed in every test by default. This can be disabled by adding `#[disable_predeployed_contracts]` attribute to test.
- added option to display trace of contracts execution. Read more [here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/debugging.html)

#### Changed

- "Success data" message is no longer printed when a test using the `#[should_panic]` attribute passes

### Cast

#### Added

- when using `sncast call` the response will be printed as a Cairo-like string representation of the return values

#### Changed

- The supported RPC version is now 0.8.1

## [0.42.0] - 2025-04-28

### Forge

#### Added

- Safe dispatchers can now be used inside contracts

#### Changed

- Minimal supported Scarb version is now `2.9.1`
- Improved display of backtrace for contracts that panicked, when `panic-backtrace = true` in `Scarb.toml`. Without using this feature, the backtrace may be less accurate than before.
  As of this release, this feature is available only in `scarb nightly-2025-03-27`.

#### Fixed

- The state correctly reverts after failed internal calls

### Cast

#### Fixed

- Bug that prevented from passing values to `--arguments` that started with a leading minus `-` sign.
- User is now prompted to save an imported or deployed account in `sncast` config even when using `--network` flag

## [0.41.0] - 2025-04-08

### Forge

#### Added

- `--template` flag to `snforge new` command that allows selecting a template for the new project. Possible values are `balance-contract` (default), `cairo-program` and `erc20-contract`

#### Fixed

- fixed incorrect extra newlines in test summary

### Cast

#### Added

- Support for `array![].span()` in `--arguments` command

#### Changed

- `verify` command now supports the `--class-hash` for Walnut verification

#### Removed

- `NftScan` is no longer supported as `block-explorer` option

## [0.40.0] - 2025-03-26

### Cast

#### Added

- `--l1-gas`, `--l1-gas-price`, `--l2-gas`, `--l2-gas-price`, `--l1-data-gas`, `--l1-data-gas-price` flags
- methods for fee settings creation, in `FeeSettingsTrait`: `max_fee()`, `resource_bounds()` and `estimate()` (in `sncast_std`)

#### Changed

- Updated argent class hash used in account creation to v0.4.0
- wrapped error for `ContractError` is now of type `ContractErrorData` (in `sncast_std`)
- field `execution_error` in `TransactionExecutionErrorData` is now of type `ContractExecutionError` (in `sncast_std`)
- Using Braavos accounts is temporarily disabled because they don't yet work with the RPC version supported by `sncast`
- `sncast script init` command now initializes project with the `sncast_std` dependency from the [registry](https://scarbs.xyz/packages/sncast_std)

#### Removed

- `--max-gas` and `--max-gas-unit-price` flags
- `max_gas`, `max_gas_unit_price` fields in `FeeSettings` (in `sncast_std`)

## [0.39.0] - 2025-03-19

### Forge

#### Added

- `snforge completion` command - used to generate autocompletion script
- Cheats for `get_block_hash_syscall`
- new `--tracked-resource` flag, that will change currently tracked resource
  (`cairo-steps` for vm resources - default; `sierra-gas` for sierra gas consumed resources in cairo native)
- Testing events api improvements. New `IsEmitted` trait. Implemented `Into<snforge_std::Event>` for `starknet::Event` and `PartialEq` trait implementations for `snforge_std::Event` and `snforge_std::Events`.


#### Changed
- gas is now reported using resource bounds triplet (l1_gas, l1_data_gas and l2_gas)
- `available_gas` now accepts named arguments denoting resource bounds (eg `#[available_gas(l1_gas: 1, l1_data_gas: 2, l2_gas: 3)]`)

#### Fixed

- Bug with file locking that prevented forking from working on Windows

### Cast

#### Added

- `sncast completion` command - used to generate autocompletion script

## [0.38.3] - 2025-03-07

### Forge

#### Fixed

- Issue with uploading `snforge_std` to scarbs package registry that prevented it from including package reexports required in Scarb >= 2.11.0

## [0.38.2] - 2025-03-06

### Forge

#### Changed

- Fork cache version is pinned to the forge version.

#### Fixed

- `snforge_scarb_plugin` now emits an error when parameters are passed without using the `#[fuzzer]` attribute
- A bug that was causing execution to hang if using forking

## [0.38.0] - 2025-02-25

### Forge

#### Added

- `snforge clean` command - used to manage and remove files generated by snforge. It supports cleaning the following components: coverage, profile, cache, trace, all
- `snforge new` now adds the `snfoundry_trace`, `coverage`, and `profile` directories to `.gitignore`.
- Custom types can be used in fuzz testing by implementing the `Fuzzable` trait
- Support for Cairo 2.10.0

#### Changed

- It is now required to include the `#[fuzzer]` attribute for fuzz tests to work
- Scarb `2.8.5` is now the minimal recommended version. Using Starknet Foundry with versions below it is no longer officially supported and may not work.

#### Deprecated

- `snforge clean-cache` command

### Cast

#### Changed

- `--name` flag is now optional when using `account create` (default name is generated)

## [0.37.0] - 2025-02-03

### Forge

#### Added

- Rust is no longer required to use `snforge` if using Scarb >= 2.10.0 on supported platforms - precompiled `snforge_scarb_plugin` plugin binaries are now published to [package registry](https://scarbs.xyz) for new versions.
- Added a suggestion for using the `--max-n-steps` flag when the Cairo VM returns the error: `Could not reach the end of the program. RunResources has no remaining steps`.

#### Fixed

- coverage validation now supports comments in `Scarb.toml`

### Cast

#### Added

- Default RPC providers under `--network` flag

#### Changed

- Renamed `--network` flag to `--network-name` in `sncast account delete` command

#### Fixed

- Bug resulting in value passed for `max_fee` being ignored in cast scripts when using `deploy` with STRK token

#### Removed

- `--fee-token` and `--version` flags, subsequently support for transaction versions other than v3
- Support for ETH transactions in scripts

## [0.36.0] - 2025-01-15

### Forge

#### Changed

- Trace files saved in `snfoundry_trace` directory will now use `_` as separators instead of `::`

### Cast

#### Added

- When using `--max-fee` with transactions v3, calculated max gas and max gas unit price are automatically validated to ensure they are greater than 0 after conversion
- interactive interface that allows setting created or imported account as the default

#### Changed

- Values passed to the `--max-fee`, `--max-gas`, and `--max-gas-unit-price` flags must be greater than 0

#### Deprecated

- `--version` flag

## [0.35.1] - 2024-12-16

### Forge

#### Fixed

- Minimal Rust version in requirements check is the same as in docs (`1.80.1`)
- `snforge` produces trace for contracts even if they fail or panic (assuming test passed)

## [0.35.0] - 2024-12-13

### Forge

#### Added

- Requirements validation during `snforge` runtime
- `snforge check-requirements` command
- `snforge new` command

#### Changed

- `snforge_scarb_plugin` will now also emit warnings when errors occur
- `snforge_std` migrated to `2024_07` edition
- `snforge_std` from scarbs package registry is now used in `snforge new` template

#### Deprecated

- `snforge init` command

### Cast

#### Added

- `account create` command shows prepared deployment command

#### Changed

- `--version` flag is now optional and `v3` will be used by default
- Displaying underlying RPC error instead of "Unknown RPC error" in edge cases

#### Deprecated

- `--fee-token` flag - `strk` will be used by default

## [0.34.0] - 2024-11-26

### Forge

#### Added

- `generate_random_felt()` for generating (pseudo) random felt value.
- Printing information about compiling Sierra using `universal-sierra-compiler`
- Displaying backtrace when contract call fails

#### Changed

- Tests config run is now executed in parallel resulting in faster `snforge test` setup in some cases

### Cast

#### Added

- You can skip `--name` flag when using `account import` - a default name will be generated.
- Addresses outputted when calling `sncast account create`, `sncast deploy` and `sncast declare` are now padded to 64 characters length and prefixed with `0x0`
- Globally available configuration to store profiles to share between projects.

#### Changed

- Changed return type of `declare` in Cairo Deployment Scripts so it can handle already declared contracts without failing
- Allow using `show-config` command without providing rpc url

## [0.33.0] - 2024-11-04

### Cast

#### Added

- You can now use numbers without quotes as inputs for calls in multicall config file.
- New `--arguments` flag to `call`, `invoke` and `deploy` for automatic conversion of Cairo expressions instead of serialized form.

### Forge

#### Changed

- You can now pass arguments to `cairo-profiler` and `cairo-coverage`. Everything after `--` will be passed to underlying binary. E.g.
  `snforge test --build-profile -- --show-inlined-functions`
- You can't use now `--coverage` and `--build-profile` flags at the same time. If you want to use both, you need to run
  `snforge test` twice with different flags.
- Contract artifacts are compiled to CASM concurrently.
- Starknet artifacts are now loaded from all tests targets
- Cairo Edition in `snforge init` template set to `2024_07`

#### Fixed

- Scarb features work with optimized compilation
- Custom test targets are now supported with optimized compilation
- Calling contract functions via safe-dispatcher now returns an `Err` when attempting to invoke a non-existent entry point, instead of causing a panic.

## [0.32.0] - 2024-10-16

### Cast

#### Changed

- Short option for `--accounts-file` flag has been removed.
- Short option for `--contract-address` is now `-d` instead of `-a`.
- `account add` is renamed to `account import`.
- `account import` can be now used without specifying `--private-key` or `--private-key-file` flags. Instead private key will be read interactively from the user.

#### Fixed
- `account delete` command: It is no longer necessary to provide the `--url` argument each time. Either the `--url` or `--network` argument must be provided, but not both, as they are mutually exclusive.

### Forge

#### Changed

- When using test name filter with `--exact` flag, forge will try to compile only the selected test.

## [0.31.0] - 2024-09-26

### Cast

#### Changed

- `declare` and `verify` commands now use the Scarb `release` profile instead of the `dev` profile as the default for building artifacts
- StarkScan links now point to specific pages for transactions, contracts and classes.

#### Fixed

- Explorer links displayed upon committing transactions are now properly formatted
- `sncast declare` no longer fails for flat contracts (i.e. CASM artifacts with `bytecode_segment_lengths` being a number)

### Forge

#### Added

- Project generated by `snforge` contains `assert_macros` dependency with version 0.1.0 for Scarb <= 2.8.0, otherwise equal to Scarb
- Support for overriding fork configuration in test attribute with a different block ID, tag, or hash.
- `--no-optimization` flag that can be used to build contracts using the [starknet contract target](https://docs.swmansion.com/scarb/docs/extensions/starknet/contract-target.html#starknet-contract-target. This is the default behavior when using Scarb < 2.8.3

#### Changed

- For Scarb >= `2.8.3` contract artifacts are built as part of the test target now. This process speeds up the compilation time, but the behavior of the contracts potentially may not be 100% consistent with the real networks. It can be disabled using the [--no-optimization flag](https://foundry-rs.github.io/starknet-foundry/appendix/snforge/test.html#--no-optimization)
- `snforge` now validates if your project is setup to generate debug info needed for `cairo-coverage` when running  `--coverage` flag

### `snforge_scarb_plugin`

#### Fixed

- The package is now correctly versioned

## [0.30.0] - 2024-09-04

### Forge

#### Added

- Derived `Debug` and `Clone` on `trace.cairo` items
- `--coverage` flag to the `test` command. Saves trace data and then generates coverage report of test cases which pass and are not fuzz tests. You need [cairo-coverage](https://github.com/software-mansion/cairo-coverage) installed on your system.

#### Fixed

- `latest` fork block id tag validation in `Scarb.toml` is now consistent
- `RangeCheck96`,  `AddMod`, `MulMod` builtins are now properly supported
- Fixed escaping `'` in `#[should_panic]`s
- Fixed `scarb init` with snforge runner

## [0.29.0] - 2024-08-28

### Forge

#### Added

- Support for Scarb features in `snforge test` - flags the same as in Scarb. Read more [here](https://docs.swmansion.com/scarb/docs/reference/conditional-compilation.html#features)

#### Fixed

- `snforge init` no longer emits warnings
- Project template generated by `snforge init` matches new `declare` cheatcode interface and compiles properly

## [0.28.0] - 2024-08-21

### Forge

#### Changed

- Bumped Cairo version to `2.7.0`
- Max steps in tests (configured by argument `--max-n-steps`) now defaults to 10 million
if not provided (changed from 4 million).

### Cast

#### Added
- Commands that commit transactions now display links to block explorers. When in human-readable mode, `invoke`, `declare`, `deploy`, `multicall run`, `account create` and `account deploy` will display additional information with an url. A new key in Cast configuration - `block-explorer` determines which block explorer service the displayed link leads to. Possible options are:` StarkScan`, `Voyager`, `ViewBlock`, `OkLink`, `NftScan`.

#### Changed
- `account create` outputs hint about the type of the tokens required to prefund a newly created account with before deployment

- `sncast` no longer expects `--url` as a common argument. It is now required specifically by commands that utilise it, i.e. `account add`, `account create`, `account delete`, `account deploy`, `multicall run`, `script run`, `call`, `declare`, `deploy`, `invoke`, `show-config`, `tx-status`.
Commands that do not require `--url` anymore: `account list`, `multicall new`, `script init`, `verify`

### Forge

#### Changed
- Fork tests now discover chain ID via provided RPC URL, defaulting to `SN_SEPOLIA`
- `#[fork]` attribute parameters format. [Read more here](https://foundry-rs.github.io/starknet-foundry/snforge-advanced-features/fork-testing.html)
- steps counting
- Block tag changed name from `Latest`  to `latest`
- `declare` cheatcode now returns `Result<DeclareResult, Array<felt252>>` [Read more here](https://foundry-rs.github.io/starknet-foundry/appendix/snforge-library/declare.html)

## [0.27.0] - 2024-07-24

### Forge

#### Added

- `spy_messages_to_l1()` for listening in on messages to L1 sent by your contracts. [Read more here](https://foundry-rs.github.io/starknet-foundry/testing/testing-messages-to-l1.html).

#### Changed

- Renamed global cheatcodes listed [here](https://foundry-rs.github.io/starknet-foundry/appendix/cheatcodes.html) - cheatcode invocations affecting the global scope and working indefinitely, already marked with a `_global` suffix, received a `start_` prefix

### Cast

#### Added

- `verify` subcommand to verify contract (walnut APIs supported as of this version). [Read more here](https://foundry-rs.github.io/starknet-foundry/appendix/sncast/verify.html)
- support for v3 transactions on account deploy, deploy, declare, invoke
- Newest class hash for OpenZeppelin account contracts
- `account list` subcommand for listing all available accounts [Read more here](https://foundry-rs.github.io/starknet-foundry/appendix/sncast/account/list.html)

#### Changed

- `multicall new` no longer prints generated template to stdout and now requires specifying output path. [Read more here](https://foundry-rs.github.io/starknet-foundry/appendix/sncast/multicall/new.html)

## [0.26.0] - 2024-07-03

### Forge

#### Changed
- Updated event testing - read more [here](./docs/src/testing/testing-events.md) on how it now works and [here](./docs/src/appendix/cheatcodes/spy_events.md)
about updated `spy_events` cheatcode

## [0.25.0] - 2024-06-12

### Forge

#### Changed

- `SyscallResultStringErrorTrait::map_error_to_string` removed in favor of utility function (`snforge_std::byte_array::try_deserialize_bytearray_error`)

### Cast

#### Removed
- `--class-hash` flag from `account deploy` command

#### Added

- `tx-status` subcommand to get transaction status. [Read more here](./docs/src/starknet/tx-status.md)
- `tx_status` function to cast_std. [Read more here](./docs/src/appendix/sncast-library/tx_status.md)
- Support for creating argent accounts
- Support for creating braavos accounts

## [0.24.0] - 2024-05-22

### Forge

#### Removed

- `prank`, `warp`, `roll`, `elect`, `spoof` cheatcodes in favour of `cheat_execution_info`

#### Added

- `cheat_execution_info` cheatcode and per variable helpers for it

### Cast

#### Added

- New required flag `--type` to `account add` command

### Forge

#### Changed

- `SignerTrait::sign` now returns `Result` instead of failing the test

- `L1HandlerTrait::execute()` takes source address and payloads as arguments [Read more here](https://foundry-rs.github.io/starknet-foundry/appendix/cheatcodes/l1_handler.html)

- When calling to an address which does not exists, error is forwarded to cairo runtime instead of failing the test

## [0.23.0] - 2024-05-08

### Forge

#### Removed

- `event_name_hash` removal, in favour of `selector!` usage

#### Changed

- the tool now always compiles Sierra contract artifacts to CASM using
[`USC`](https://github.com/software-mansion/universal-sierra-compiler) - before it used to consume CASM artifacts
produced by Scarb if they were present. Setting up `casm = true` in `Scarb.toml` is no longer recommended - it may slow
down the compilation.
- The `replace_bytecode` cheatcode now returns `Result` with a possible `ReplaceBytecodeError`, since it may cause unexpected errors down the line when not handled properly

### Cast

#### Changed

- the tool now always compiles Sierra contract artifacts to CASM using
[`USC`](https://github.com/software-mansion/universal-sierra-compiler) - before it used to consume CASM artifacts
produced by Scarb if they were present. Setting up `casm = true` in `Scarb.toml` is no longer recommended - it may slow
down the compilation.

#### Fixed

- scripts built with release profile are now properly recognized and ran

## [0.22.0] - 2024-04-17

### Forge

#### Changed

- `deploy` / `deploy_at` now additionally return the constructor return data via `SyscallResult<(ContractAddress, Span<felt252>)>`
- `declare` returns `Result<ContractClass, Array<felt252>>` instead of `ContractClass`
- `L1HandlerTrait::execute()` returns `SyscallResult<()>`
- `SyscallResultStringErrorTrait::map_string_error` renamed to `SyscallResultStringErrorTrait::map_error_to_string`
- `var` now supports `ByteArray` with double quoting, and returns `Array<felt252>` instead of a single `felt252`

#### Removed
- `snforge_std::RevertedTransaction`

## [0.21.0] - 2024-04-03

### Forge

#### Changed

- `read_txt` and `read_json` now supports `ByteArray`

### Cast

#### Added

- sncast script idempotency feature - every action done by the script that alters the network state will be tracked in state file,
and won't be replayed if previously succeeded

## [0.20.1] - 2024-03-22

## [0.20.0] - 2024-03-20

### Forge

#### Added

- variants of cheatcodes with `CheatSpan` (read more [here](https://foundry-rs.github.io/starknet-foundry/testing/using-cheatcodes#setting-cheatcode-span))
- Providing configuration data with env variables [DOCS](https://foundry-rs.github.io/starknet-foundry/projects/configuration.html#environmental-variables)

#### Fixed

- Events emitted in cairo 0 contracts are now properly collected
- `--build-profile` no longer fails silently (compatible with [`cairo-profiler`](https://github.com/software-mansion/cairo-profiler) 0.2.0)

#### Changed

- Default `chain_id` has been changed from `SN_GOERLI` to `SN_SEPOLIA`
- Supported RPC version is now 0.7.0
- Gas calculation is in sync with starknet 0.13.1 (with EIP 4844 blob usage enabled)
- Resources displayed (steps, builtins) now include OS costs of syscalls

### Cast

#### Added

- Support for OpenZeppelin Cairo 1 (or higher) accounts creation, deployment and usage
- Providing configuration data with env variables [DOCS](https://foundry-rs.github.io/starknet-foundry/projects/configuration.html#environmental-variables)

#### Changed

- Supported RPC version is now 0.7.0
- Default class hash in `account create` and `account deploy` has been changed to [cairo2 class hash](https://starkscan.co/class/0x04c6d6cf894f8bc96bb9c525e6853e5483177841f7388f74a46cfda6f028c755)

## [0.19.0] - 2024-03-06

### Forge

⚠️ This version requires installing external [universal-sierra-compiler (v2.0.0)](https://github.com/software-mansion/universal-sierra-compiler) ⚠️

#### Added

- [`replace_bytecode`](https://foundry-rs.github.io/starknet-foundry/appendix/cheatcodes/replace_bytecode.html) cheatcode
- result of the call to the trace
- added `--build-profile` flag to the `--test` command. Saves trace data and then builds profiles of test cases which pass and are not fuzz tests. You need [cairo-profiler](https://github.com/software-mansion/cairo-profiler) installed on your system.
- dependency on the [universal-sierra-compiler](https://github.com/software-mansion/universal-sierra-compiler)
binary, which will allow forge to be independent of sierra version


#### Changed

- `var()`, `read_txt()`, `read_json()`, `FileTrait::new()`, `declare()` now use regular strings (`ByteArray`) instead of short strings (`felt252`)
- `start_mock_call()`, `stop_mock_call()`, `L1Handler` now use selector (`selector!()`) instead of names

### Cast

#### Changed

- `declare()` now uses regular strings (`ByteArray`) instead of short strings (`felt252`)
- `call()` and `invoke()` now require function selector (`selector!()`) instead of function name in scripts (sncast_std)

#### Removed

- `--path-to-scarb-toml` optional flag that allowed to specify the path to the `Scarb.toml` file
- `--deployed` flag from `account add` subcommand

## [0.18.0] - 2024-02-21

### Forge

#### Added

- contract names to call trace
- `--max-n-steps` argument that allows setting own steps limit

#### Changed

- Unknown entry point error when calling a contract counts as a panic
- Cairo edition set to `2023_11`

#### Fixed

- Calling Cairo 0 contract no longer cancels cheatcodes in further calls

### Cast

#### Added

- `script init` command to generate a template file structure for deployment scripts
- Warning is emitted when executing sncast commands if the node's JSON-RPC version is incompatible

#### Changed

- to run a deployment script it is required to use `script run` subcommand

## [0.17.1] - 2024-02-12

### Cast

#### Changed

- fixed a bug where a profile was passed to scarb even when it did not exist
- error handling from inside deployment scripts is now possible (`declare`, `deploy`, `call`, `invoke` now return `Result<T, ScriptCommandError>`)

### Forge

#### Added

- `map_string_error` for use with dispatchers, which automatically converts string errors from the syscall result (read more [here](https://foundry-rs.github.io/starknet-foundry/testing/contracts#handling-errors))

## [0.17.0] - 2024-02-07

### Forge

#### Added

- Warning in fork testing is emitted, when node JSON-RPC version is incompatible
- `get_call_trace` library function for retrieving call trace in tests

#### Changed

- Gas estimation is now aligned with the Starknet v0.13

#### Removed

- `snforge_std::PrintTrait` - use `print!`, `println!` macros and / or `core::debug::PrintTrait` instead

#### Fixed

- Gas used in constructors and handling of L1 messages is now properly included in total gas cost

### Cast

#### Changed

- sncast tool configuration is now moved away from `Scarb.toml` to `snfoundry.toml` file. This file must be present in current or any parent directories in order to use profiles.

#### Added

- `--package` flag for `declare` and `script` subcommands, that specifies scarb package to work with
- `Debug` and `Display` impls for script subcommand responses - use `print!`, `println!` macros instead of calling `.print()`

## [0.16.0] - 2024-01-26

### Forge

#### Added
- Bump to cairo 2.5.0

#### Changed

- `SafeDispatcher`s usages need to be tagged with `#[feature("safe_dispatcher)]` (directly before usage), see [the shamans post](https://community.starknet.io/t/cairo-v2-5-0-is-out/112807#safe-dispatchers-15)

## [0.15.0] - 2024-01-24

### Forge

#### Added

- `--detailed-resources` flag for displaying additional info about used resources
- `store` and `load` cheatcodes
- `--save-trace-data` flag to `snforge test` command. Traces can be used for profiling purposes.

#### Changed

- `available_gas` attribute is now supported (Scarb >= 2.4.4 is required)

#### Fixed

- Error message for tests that should panic but pass

### Cast

#### Changed

- the 'pending' block is used instead of 'latest' as the default when obtaining the nonce

## [0.14.0] - 2024-01-11

### Forge

#### Added

- `Secp256k1` and `Secp256r1` curves support for `KeyPair` in `snforge_std`

#### Changed

- maximum number of computational steps per call set to current Starknet limit (3M)
- `mean` and `std deviation` fields are displayed for gas usage while running fuzzing tests
- Cairo edition in `snforge_std` and `sncast_std` set to `2023_10`
- `snforge_std::signature` module with `stark_curve`, `secp256k1_curve` and `secp256r1_curve` submodules

#### Fixed

- Safe library dispatchers in test code no longer propagate errors when not intended to

## [0.13.1] - 2023-12-20

### Forge

#### Added

- `assert_not_emitted` assert to check if an event was not emitted

#### Changed

- fields from `starknet::info::v2::TxInfo` are now part of `TxInfoMock` from `snforge_std::cheatcodes::tx_info`
- consistent latest block numbers for each url are now used across the whole run when testing against forks

#### Fixed

- Parsing panic data from call contract result

### Cast

#### Added

- add support for sepolia network
- `--yes` option to `account delete` command that allows to skip confirmation prompt

#### Changed

- Argument `max-fee` in `account deploy` is now optional

## [0.13.0] - 2023-12-14

### Forge

#### Changed

- Bump cairo to 2.4.0.
- Migrated test compilation and collection to Scarb, snforge should now be compatible with every Scarb version >= 2.4.0 unless breaking changes happen

## [0.12.0] - 2023-12-06

### Forge

#### Added

- print gas usage for each test
- Support for test collector built-in in Scarb with the `--use-scarb-collector` flag. Requires at least `nightly-2023-12-04` version of Scarb.

### Cast

#### Added

- `--wait-timeout` to set timeout for waiting for tx on network using `--wait` flag (default 60s)
- `--wait-retry-interval` to adjust the time between consecutive attempts to fetch tx from network using `--wait` flag (default 5s)
- allow setting nonce in declare, deploy and invoke (using `--nonce` and in deployment scripts)
- add `get_nonce` function to cast_std
- `--private-key-file` option to `account add` command that allows to provide a path to the file holding account private key

## [0.11.0] - 2023-11-22

### Forge

#### Added

- `elect` cheatcode for mocking the sequencer address. Read more [here](./docs/src/appendix/cheatcodes/sequencer_address/start_elect.md).
- `--rerun-failed` option to run tests that failed during the last run.

#### Changed
- `start_warp` and `stop_warp` now take `CheatTarget` as the first argument instead of `ContractAddress`. Read more [here](./docs/src/appendix/cheatcodes/block_timestamp/start_warp.md).
- `start_prank` and `stop_prank` now take `CheatTarget` as the first argument instead of `ContractAddress`. Read more [here](./docs/src/appendix/cheatcodes/caller_address/start_prank.md).
- `start_roll` and `stop_roll` now take `CheatTarget` as the first argument instead of `ContractAddress`. Read more [here](./docs/src/appendix/cheatcodes/block_number/start_roll.md).

PS: Credits to @bllu404 for the help with the new interfaces for cheats!

#### Fixed

- using unsupported `available_gas` attribute now fails the specific test case instead of the whole runner

### Cast

#### Added

- MVP for cairo deployment scripts with declare, deploy, invoke and call

## [0.10.2] - 2023-11-13

### Forge

#### Changed

- Bump cairo to 2.3.1

#### Removed

- `available_gas` attribute, it didn't compute correctly gas usage. Contract functions execution cost would not be included.

## [0.10.1] - 2023-11-09

### Cast

#### Fixed

- scarb metadata in declare subcommand now takes manifest path from cli if passed instead of looking for it

## [0.10.0] - 2023-11-08

### Forge

#### Removed

- forking of the `Pending` block

#### Added

- `--color` option to control when colored output is used
- when specifying `BlockId::Tag(Latest)` block number of the used block will be printed
- printing number of ignored and filtered out tests

#### Fixed

- Segment Arena Builtin crashing with `CairoResourcesNotContainedInFeeCosts` when Felt252Dict was used

### Cast

#### Fixed

- account commands now always return valid json when `--json` flag is passed
- allow passing multiple calldata argument items without quotes
- display correct error message when account file is invalid

## [0.9.1] - 2023-10-30

### Forge

#### Fixed

- diagnostic paths referring to `tests` folder
- caching `get_class_hash_at` in forking test mode (credits to @jainkunal for catching the bug)

## [0.9.0] - 2023-10-25

### Forge

#### Added

- `#[ignore]` attribute together with `--ignored` and `include-ignored` flags - read more [here](https://foundry-rs.github.io/starknet-foundry/testing/testing.html#ignoring-some-tests-unless-specifically-requested)
- support for `deploy_syscall` directly in the test code (alternative to `deploy`)
- `snforge_std::signature` module for performing ecdsa signatures

#### Changed

- updated Cairo version to 2.3.0 - compatible Scarb version is 2.3.0:
  - tests in `src` folder now have to be in a module annotated with `#[cfg(test)]`
- `snforge_std::PrintTrait` will not convert values representing ASCII control characters to strings
- separated `snforge` to subcommands: `snforge test`, `snforge init` and `snforge clean-cache`.
Read more [here](https://foundry-rs.github.io/starknet-foundry/appendix/snforge.html).
- `starknet::get_block_info` now returns correct block info in a forked block

### Cast

#### Added

- `show-config` subcommand to display currently used configuration
- `account delete` command for removing accounts from the accounts file
- `--hex-format` flag has been added

#### Removed

- `-i` short for `--int-format` is removed, now have to use the full form `--int-format`

## [0.8.3] - 2023-10-17

### Forge

#### Changed

- Test from different crates are no longer run in parallel
- Test outputs are printed in non-deterministic order

#### Fixed

- Test output are printed in real time again
- Bug when application would not wait for tasks to terminate after execution was cancelled

## [0.8.2] - 2023-10-12

### Forge

#### Fixed
- incorrect caller address bug

## [0.8.1] - 2023-10-12
### Forge

#### Fixed
- significantly reduced ram usage

## [0.8.0] - 2023-10-11

### Forge

#### Added

- `#[fuzzer(...)]` attribute allowing to specify a fuzzer configuration for a single test case
- Support for `u8`, `u16`, `u32`, `u64`, `u128`, `u256` types to fuzzer
- `--clean-cache` flag
- Changed interface of `L1Handler.execute` and `L1Handler` (dropped `fee` parameter, added result handling with `RevertedTransaction`)
- Contract now has associated state, more about it [here](https://foundry-rs.github.io/starknet-foundry/testing/testing_contract_internals.html)
- cheatcodes (`prank`, `roll`, `warp`) now work on forked Cairo 0 contracts

#### Changed

- Spying events interface is updated to enable the use of events defined inside contracts in assertions
- Test are executed in parallel
- Fixed inconsistent pointers bug https://github.com/foundry-rs/starknet-foundry/issues/659
- Fixed an issue where `deploy_at` would not trigger the constructors https://github.com/foundry-rs/starknet-foundry/issues/805

### Cast

#### Changed

- dropped official support for cairo 1 compiled contracts. While they still should be working without any problems,
from now on the only officially supported cairo compiler version is 2

## [0.7.1] - 2023-09-27

### Forge

#### Added

- `var` library function for reading environmental variables

#### Fixed
- Using any concrete `block_id` when using forking mode, would lead to crashes

## [0.7.0] - 2023-09-27

### Forge

#### Added

- Support for scarb workspaces
- Initial version of fuzz testing with randomly generated values
- `#[fork(...)]` attribute allowing testing against a network fork

#### Changed

- Tests are collected only from a package tree (`src/lib.cairo` as an entrypoint) and `tests` folder:
  - If there is a `lib.cairo` file in `tests` folder, then it is treated as an entrypoint to the `tests` package from which tests are collected
  - Otherwise, all test files matching `tests/*.cairo` regex are treated as modules and added to a single virtual `lib.cairo`, which is treated as described above

### Cast

#### Added

- `account add` command for importing accounts to the accounts file
- `account create` command for creating openzeppelin accounts with starkli-style keystore
- `account deploy` command for deploying openzeppelin accounts with starkli-style keystore

### Changed

- `--add-profile` no longer accepts `-a` for short
- allow the `id` property in multicalls to be referenced in the inputs of `deploy` and `invoke` calls

## [0.6.0] - 2023-09-13

### Forge

#### Added

- `deploy_at` cheatcode
- printing failures summary at the end of an execution
- filtering tests now uses an absolute module tree path — it is possible to filter tests by module names, etc.

#### Fixed

- non-zero exit code is returned when any tests fail
- mock_call works with dispatchers if contract does not exists

### Cast

#### Added

- support for starkli-style accounts, allowing the use of existing accounts

#### Changed

- fixed misleading error message when there was no scarb in PATH and `--path-to-scarb-toml` was passed
- modified `multicall new` command output, to be in line with other commands outputs

## [0.5.0] - 2023-08-30

### Forge

#### Added

- support for `keccak_syscall` syscall. It can be used directly in cairo tests
- `l1_handler_execute` cheatcode
- support for `roll`ing/`warp`ing/`prank`ing the constructor logic (precalculate address, prank, assert pranked state in constructor)
- `spy_events` cheatcode
- Functions `read_json` and `FileParser<T>::parse_json` to load data from json files and deserialize it

#### Changed

- rename `TxtParser` trait to `FileParser`
- rename `parse_txt` trait to `read_txt`
- support for printing in contracts
- `spoof` cheatcode
- snforge command-line flag `--init`

### Cast

#### Added

- Support for custom networks - accounts created on custom networks are saved in `accounts-file` under network's
  chain_id
- `accounts-file` field in Scarb.toml profile
- Include the class hash of an account contract in the `accounts-file`

#### Removed

- `--network` option together with the `network` field in Scarb.toml profile — previously used as a validation factor;
  now networks are identified by their chain_id

## [0.4.0] - 2023-08-17

### Forge

#### Added

- `#[should_panic]` attribute support
- Documentation to public methods
- Information sections to documentation about importing `snforge_std`
- Print support for basic numeric data types
- Functions `parse_txt` and `TxtParser<T>::deserialize_txt` to load data from plain text files and serialize it
- `get_class_hash` cheatcode
- `mock_call` cheatcode
- `precalculate_address` cheatcode

#### Changed

- Exported `snforge_std` as a Scarb package, now you have to import it explicitly with e.g. `use snforge_std::declare`
  and add it as a dependency to your Scarb.toml

```toml
[dependencies]
# ...
snforge_std = { git = "https://github.com/foundry-rs/starknet-foundry", tag = "v0.4.0" }
```

- Moved `ForgeConfigFromScarb` to `scarb.rs` and renamed to `ForgeConfig`
- Made private:
    - `print_collected_tests_count`
    - `print_running_tests`
    - `print_test_result`
    - `print_test_summary`
    - `TestCaseSummary::from_run_result`
    - `TestCaseSummary::skipped`
    - `extract_result_data`
    - `StarknetArtifacts`
    - `StarknetContractArtifactPaths`
    - `StarknetContract`
- Split `dependencies_for_package` into separate methods:
    - `paths_for_package`
    - `corelib_for_package`
    - `target_name_for_package`
    - `compilation_unit_for_package`

- Fails test when user tries to use syscalls not supported by forge test runner
- Updated cairo-lang to 2.1.0, starknet-api to 0.4.1 and blockifier to 0.2.0-rc0

### Cast

#### Added

- Added `--class-hash` flag to account create/deploy, allowing for custom openzeppelin account contract class hash

## [0.3.0] - 2023-08-02

### Forge

#### Added

- `warp` cheatcode
- `roll` cheatcode
- `prank` cheatcode
- Most unsafe libfuncs can now be used in contracts

#### Changed

- `declare` return type to `starknet::ClassHash`, doesn't return a `Result`
- `PreparedContract` `class_hash` changed to `starknet::ClassHash`
- `deploy` return type to `starknet::ContractAddress`

#### Fixed

- Using the same cairo file names as corelib files no longer fails test execution

### Cast

#### Added

- multicall as a single transaction
- account creation and deployment
- `--wait` flag to wait for transaction to be accepted/rejected

#### Changed

- sierra and casm artifacts are now required in Scarb.toml for contract declaration
- improved error messages

## [0.1.1] - 2023-07-26

### Forge & Cast

#### Fixed

- `class_hash`es calculation
- Test collection

## [0.1.0] - 2023-07-19

### Forge & Cast

#### Added

- Initial release
