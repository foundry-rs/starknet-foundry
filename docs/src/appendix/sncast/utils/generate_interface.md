# `generate-interface`

Generate Cairo interface from a deployed contract. The generated file includes interface traits and types defined in the contract's ABI.

Provide exactly one of `--class-hash` or `--contract-address`.

## `<OUTPUT>`

Required.

Path to the generated file. The path must end in `.cairo`.

## `--class-hash, -g <CLASS_HASH>`

Class hash of a contract. It can be either:
- Felt in hex (prefixed with `0x`) or decimal representation.
- `@alias` defined in `[sncast.<profile>.aliases]` in `snfoundry.toml`. See [aliases](../../../starknet/aliases.md).

## `--contract-address, -d <CONTRACT_ADDRESS>`

The address of a contract. It can be either:
- Felt in hex (prefixed with `0x`) or decimal representation.
- `@alias` defined in `[sncast.<profile>.aliases]` in `snfoundry.toml`. See [aliases](../../../starknet/aliases.md).

## `--url, -u <RPC_URL>`

Optional.

Starknet RPC node url address.

Overrides url from `snfoundry.toml`.

## `--network <NETWORK>`

## `--network <NETWORK>`
Optional.

Use predefined network with a public provider

Possible values: `mainnet`, `sepolia`, `devnet`.

Overrides network from `snfoundry.toml`.

## `--block-id, -b <BLOCK_ID>`

Optional.

Block identifier on which balance should be fetched.
Possible values: `pre_confirmed`, `latest`, block hash (0x prefixed string), and block number (u64).
`pre_confirmed` is used as a default value.

## `--force`

Optional.

Replace the output file if it already exists.
