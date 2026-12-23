# `call`
Call a smart contract on Starknet with the given parameters.

## `--contract-address, -d <CONTRACT_ADDRESS>`
Required.

The address of the contract being called. It can be either:
- Felt in hex (prefixed with `0x`) or decimal representation.
- `@alias` defined in `[sncast.<profile>.aliases]` in `snfoundry.toml`. See [aliases](../../starknet/aliases.md).

## `--function, -f <FUNCTION_NAME>`
Required.

The name of the function being called.

## `--url, -u <RPC_URL>`
Optional.

Starknet RPC node url address.

Overrides url from `snfoundry.toml`.

## `--network <NETWORK>`
Optional.

Use predefined network with public provider

Possible values: `mainnet`, `sepolia`, `devnet`.

Overrides network from `snfoundry.toml`.

## `--calldata, -c <CALLDATA>`
Optional.
Conflicts with: [`--arguments`](#--arguments)

Inputs to the function, represented by a list of space-delimited values, e.g. `0x1 2 0x3`.
Each token may be:
- Felt in hex (prefixed with `0x`) or decimal representation.
- `@alias` defined in `[sncast.<profile>.aliases]` in `snfoundry.toml`. See [aliases](../../starknet/aliases.md).

## `--arguments`
Optional.
Conflicts with: [`--calldata`](#--calldata--c-calldata)

Function arguments provided as a comma-separated string of Cairo expressions.
For example: `--arguments '1, 2, MyStruct { x: 1, y: 2 }, MyEnum::Variant'`

For more information on supported expressions and syntax, see [Calldata Transformation](../../starknet/calldata-transformation.md).

## `--block-id, -b <BLOCK_ID>`
Optional.

Block identifier on which call should be performed.
Possible values: `pre_confirmed`, `latest`, `l1_accepted`, block hash (0x prefixed string), and block number (u64).
`pre_confirmed` is used as a default value.
