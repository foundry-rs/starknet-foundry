# `import-starkli`

Convert a starkli account JSON file and encrypted keystore into a native sncast account.

The account metadata is stored in the V2 accounts file and the existing encrypted keystore becomes its tagged signer. Subsequent commands select the account by name (`--account`) and read the keystore path from the accounts file.

Only deployed accounts can be imported. The address is read from `deployment.address`; a file without it is rejected. To import such an account, deploy it first, or import it manually with [`sncast account import --address`](./import.md).

Whether the account is deployed, its class hash, and whether its class is a legacy (Cairo 0) class are read from the selected network rather than from the account file. If no contract is deployed at the address, the import fails, regardless of the file's `deployment.status`. If the file contains `deployment.class_hash`, it must match the class hash of the deployed account; if it omits it, the class hash is taken from the network.

Because the address is never derived from the account metadata, accounts created by older versions of starkli, wallets or `sncast account create --keystore` are supported as long as they are deployed.

Argent (`ready`) accounts with a guardian are not supported, because sncast signs transactions with the owner key only. The guardian is read from the deployed account, not from the account file, so an account whose guardian was changed after the file was created is checked against its current state.

## `--account-file <PATH>`
Required. Path to the starkli JSON account file.

## `--keystore <PATH>`
Required. Path to the existing starkli encrypted keystore. The keystore is not copied: relative paths are resolved against the current working directory and stored as absolute paths, so moving or deleting the file breaks the account.

## `--name, -n <NAME>`
Optional. Name of the native account. A name is generated when omitted.

## `--keystore-password-env <ENVIRONMENT_VARIABLE>`
Optional. Environment variable containing the keystore password, recorded as the account's future password source. The password itself is never stored. If not passed, `SNCAST_KEYSTORE_PASSWORD` is used. If the variable is not set, the password is prompted for in an interactive terminal.

## `--url, -u <RPC_URL>` / `--network <NETWORK>`
Select the network. The account is stored under the chain ID of this network, e.g. `SN_SEPOLIA`.

## `--add-profile <NAME>`
Optional. Add a native account profile to `snfoundry.toml`.

## `--silent`
Optional. Do not prompt to make the imported account the default.
