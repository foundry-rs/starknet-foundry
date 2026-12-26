# `verify`
Verify Cairo contract on a chosen verification provider.

## `--class-hash, -g <CLASS_HASH>`

Optional. Required if `--contract-address` is not provided.

The class hash of the contract that is to be verified. It can be either:
- Felt in hex (prefixed with `0x`) or decimal representation.
- `@alias` defined in `[sncast.<profile>.aliases]` in `snfoundry.toml`. See [aliases](../../starknet/aliases.md).

## `--contract-address, -d <CONTRACT_ADDRESS>`

Optional. Required if `--class-hash` is not provided.

The address of the contract that is to be verified. It can be either:
- Felt in hex (prefixed with `0x`) or decimal representation.
- `@alias` defined in `[sncast.<profile>.aliases]` in `snfoundry.toml`. See [aliases](../../starknet/aliases.md).

## `--contract-name, -c <CONTRACT_NAME>`
Required.

The name of the contract. The contract name is the part after the `mod` keyword in your contract file.
This argument also accepts a module tree path, for example `hello_sncast::contracts::HelloSncast` or `contracts::HelloSncast`.

## `--verifier, -v <VERIFIER>`
Required.

The verification provider to use for the verification. Possible values are:
* `starkloupe`
* `voyager`
* `starkscan`

## `--network <NETWORK>`
Optional.

The network on which block explorer will perform the verification. Possible values are:
* `mainnet`
* `sepolia`

## `--url, -u <RPC_URL>`
Optional.

Starknet RPC node url address. Will use public provider if not set.

## `--package <NAME>`
Optional.

Name of the package that should be used.

If supplied, a contract from this package will be used. Required if more than one package exists in a workspace.

## `--target-name <TARGET_NAME>`
Optional. Applies only to `--verifier starkscan`.

Select a declared `[[target.starknet-contract]]` by its name. Required when
the selected package declares more than one Starknet target. With one target,
that target is used. Unknown names and ambiguous omitted targets fail locally.
Contract matching remains scoped to the selected package and target; use the
full `--contract-name` module path if contract names are ambiguous there.

## `--confirm-verification`
Optional.

If passed, assume "yes" as answer to confirmation prompt and run non-interactively.

## `--test-files`
Optional.

Include test files under `src/` for verification. Only applies to `voyager`.

## `--publish-source`

Optional. Applies only to `--verifier starkscan`.
Publish the selected source files after exact verification. Omitted means the
source remains private. Review the [Starkscan workflow](../../starknet/verify.md#starkscan)
and source-publication terms before opting in.
