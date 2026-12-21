# `devnet`

Interact with a running Starknet Devnet instance.

- [`balance get`](./balance/get.md) reads an account balance.
- [`balance mint`](./balance/mint.md) mints tokens to an account.

Select a deployed account with the global [`--account`](../common.md#--account--a-account_name) flag or the account setting in `snfoundry.toml`.
You can use a [predeployed account](../../../starknet/integration_with_devnet.md#predeployed-accounts).

## `--url, -u <URL>`

Optional. The RPC URL of the Devnet instance.
When omitted, `sncast` attempts to detect the running instance.
