# Creating And Deploying Accounts

Account is required to perform interactions with Starknet (only calls can be done without it). Starknet Foundry `sncast`
supports
entire account management flow with the `sncast account create` and `sncast account deploy` commands.

Difference between those two commands is that the first one creates account information (private key, address and more)
and the second one deploys it to the network. After deployment, account can be used to interact with Starknet.

To remove an account from the accounts file, you can use  `sncast account delete`. Please note this only removes the
account information stored locally - this will not remove the account from Starknet.

> 💡 **Info**
> Accounts creation and deployment is supported for
>  - OpenZeppelin
>  - Ready (with guardian set to 0)
>  - Braavos

## Examples

### Creating an Account

Do the following to start interacting with the Starknet:

#### Create account with the `sncast account create` command

```shell
$ sncast \
    account create \
    --network sepolia \
    --name new_account
```

<details>
<summary>Output:</summary>

```shell
Success: Account created

Address: 0x[..]

Account successfully created but it needs to be deployed. The estimated deployment fee is [..] STRK. Prefund the account to cover deployment transaction fee

After prefunding the account, run:
sncast --accounts-file [..]accounts.json account deploy --url [..] --name new_account

To see account creation details, visit:
account: https://sepolia.voyager.online/contract/[..]
```

</details>
<br>

For a detailed CLI description, see [account create command reference](../appendix/sncast/account/create.md).

See more advanced use cases below or jump directly to the section [here](#advanced-use-cases).

#### Prefund generated address with tokens

To deploy an account in the next step, you need to prefund it with STRK tokens (read more about them [here](https://docs.starknet.io/learn/protocol/accounts#deploying-a-new-account)).
You can do it both by sending tokens from another starknet account or by bridging them
with [StarkGate](https://starkgate.starknet.io/).

> 💡 **Info**
> When deploying on a Sepolia test network, you can also fund your account with artificial tokens via
> the [Starknet Faucet](https://starknet-faucet.vercel.app)
> ![image](images/starknet-faucet-sepolia.png)

#### Deploy account with the `sncast account deploy` command

<!-- TODO(#2736) -->
<!-- { "ignored": true } -->
```shell
$ sncast \
    account deploy \
    --network sepolia \
	--name new_account
```

<details>
<summary>Output:</summary>

```shell
Success: Account deployed

Transaction Hash: 0x[..]

To see invocation details, visit:
transaction: https://sepolia.voyager.online/tx/[..]
```

</details>
<br>

For a detailed CLI description, see [account deploy command reference](../appendix/sncast/account/deploy.md).

## Managing Accounts

If you created an account with `sncast account create` it by default it will be saved in
`~/.starknet_accounts/starknet_open_zeppelin_accounts.json` file which we call `default accounts file` in the following
sections.

Native accounts files use a versioned schema. Version 2 groups accounts by the chain ID of their network (e.g. `SN_SEPOLIA`) below the `accounts` field and gives every account exactly one explicitly tagged signer:

```json
{
  "version": 2,
  "accounts": {
    "SN_SEPOLIA": {
      "alice": {
        "public_key": "0x123",
        "address": "0x456",
        "deployed": true,
        "signer": {
          "type": "keystore",
          "path": "keys/alice.json",
          "password_env": "ALICE_KEYSTORE_PASSWORD"
        }
      }
    }
  }
}
```

Supported signer types are `private_key`, `keystore`, and `ledger`. Relative keystore paths are resolved from the accounts file's directory, not the current working directory.

### [`account import`](../appendix/sncast/account/import.md)

To import an account to the `default accounts file`, use the `account import` command.

<!-- TODO(#4225) -->
<!-- { "ignored": true } -->
```shell
$ sncast \
    account import \
	--network sepolia \
    --name my_imported_account \
    --address 0x3a0bcb72428d8056cc7c2bbe5168ddfc844db2737dda3b4c67ff057691177e1 \
    --private-key 0x2 \
    --type oz
```

### [`account list`](../appendix/sncast/account/list.md)

List all accounts saved in `accounts file`, grouped based on the chain IDs they are defined on.

<!-- TODO(#2736) -->
<!-- { "ignored_output": true } -->
```shell
$ sncast account list
```

<details>
<summary>Output:</summary>

```shell
Accounts File:  [..]

SN_SEPOLIA
  my_account
    Address:    0x6f4621e7ad43707b3f69f9df49425c3d94fdc5ab2e444bfa0e7e4edeff7992d
    Type:       OpenZeppelin
    Deployed:   true
    Public Key: 0x48234b9bc6c1e749f4b908d310d8c53dae6564110b05ccf79016dca8ce7dfac

  new_account
    Address:    [..]
    Type:       OpenZeppelin
    Deployed:   false
    Public Key: [..]
    Class Hash: [..]
    Salt:       [..]
    Legacy:     false

To include private keys in the output, run with --display-private-keys or -p
```

</details>
<br>

You can specify a custom location for the accounts file with the `--accounts-file` or `-f` flag.
There is also possibility to show private keys with the `--display-private-keys` or `-p` flag.

### [`account delete`](../appendix/sncast/account/delete.md)

Delete an account from `accounts-file` and its associated Scarb profile. If you pass this command, you will be asked to
confirm the deletion.

<!-- TODO(#4225) -->
<!-- { "ignored": true } -->
```shell
$ sncast account delete \
    --name new_account \
    --chain-id SN_SEPOLIA
```

### [`account migrate`](../appendix/sncast/account/migrate.md)

Legacy unversioned accounts files remain readable. Upgrade the selected accounts file (the default one, or the one passed with `--accounts-file`) explicitly with:

```shell
$ sncast account migrate
```

Network names used by V1 files are replaced by chain IDs, e.g. `alpha-sepolia` becomes `SN_SEPOLIA`. The original V1 document is saved beside it with a `.v1.bak` suffix, e.g. `accounts.json.v1.bak`. Read-only commands never rewrite a V1 file; the first successful account mutation also upgrades it automatically.

### Advanced Use Cases

#### Custom Account Contract

By default, `sncast` creates/deploys an account
using [OpenZeppelin's account contract class hash](https://voyager.online/class/0x05b4b537eaa2399e3aa99c4e2e0208ebd6c71bc1467938cd52c798c601e43564).
It is possible to create an account using custom openzeppelin, ready or braavos contract declared to starknet. This can
be achieved
with `--class-hash` flag:

```shell
$ sncast \
    account create \
    --name new_account_2 \
    --network sepolia \
    --class-hash 0x05b4b537eaa2399e3aa99c4e2e0208ebd6c71bc1467938cd52c798c601e43564
    --type oz
```

#### [`account create`](../appendix/sncast/account/create.md) With Salt Argument

Instead of random generation, salt can be specified with `--salt`.

```shell
$ sncast \
    account create \
    --network sepolia \
    --name another_account_3 \
    --salt 0x1
```

#### Additional features provided with `account import/create`

##### Specifying [`--accounts-file`](../appendix/sncast/account/create.md#create)

Account information such as `private_key`, `class_hash`, `address` etc. will be saved to the file specified by
`--accounts-file` argument,
if not provided, the `default accounts file` will be used.

##### Specifying [`--add-profile`](../appendix/sncast/account/create.md#--add-profile-name)

When the `--add-profile` flag is used, the [profile](../projects/configuration.md#defining-profiles-in-snfoundrytoml)
is automatically created for the account.
Simply use the `--profile` argument followed by the account name in subsequent requests.

#### Using Ledger Hardware Wallet

Accounts can be created and deployed using a [Ledger hardware wallet](./ledger.md) as the signer. Pass `--ledger-path` (or `--ledger-account-id` as a shorthand) to the `account create` subcommand with an [EIP-2645 derivation path](./eip-2645-hd-paths.md).

<!-- { "requires_ledger": true } -->
```shell
$ sncast \
    account create \
    --ledger-path "m//starknet'/sncast'/0'/1'/0" \
    --network sepolia \
    --name my_ledger_account
```

<!-- { "requires_ledger": true } -->
```shell
$ sncast \
    account create \
    --ledger-account-id 1 \
    --network sepolia \
    --name my_ledger_account
```

The public key is read from the device at the specified path and the account address is calculated from it. The path is saved in the accounts file, so subsequent commands only need `--account`:

<!-- { "ignored": true } -->
```shell
$ sncast \
    --account my_ledger_account \
    account deploy \
    --network sepolia
```

A signing confirmation will appear on the Ledger device. See [Ledger Hardware Wallet](./ledger.md) for full details.

#### Using a Native Keystore Signer

`account create` can encrypt the generated key instead of storing it directly in the accounts file:

```shell
$ export ALICE_KEYSTORE_PASSWORD="a strong password"
```

<!-- { "ignored": true } -->
```shell
$ sncast \
    account create \
    --network sepolia \
    --name alice \
    --keystore keys/alice.json \
    --keystore-password-env ALICE_KEYSTORE_PASSWORD
```

An existing encrypted key can be attached during `account import` with the same two keystore options. All later commands select `alice` like any private-key or Ledger account; no global `--keystore` flag is needed.

<<<<<<< HEAD
The password is read from the signer's `password_env` if configured, otherwise from `SNCAST_KEYSTORE_PASSWORD`; a configured `password_env` never falls back to `SNCAST_KEYSTORE_PASSWORD`. If the variable is not set, an interactive terminal prompts for the password; otherwise the command fails. Password values are never written to the accounts file.
=======
Passwords are looked up from the signer's `password_env` first and then `SNCAST_KEYSTORE_PASSWORD`; an interactive terminal prompts only if neither is set. Password values are never written to the accounts file.

#### Importing a Starkli Account

Convert an existing [starkli](https://book.starkli.rs/accounts#accounts) account/keystore pair into a native account:

<!-- { "ignored": true } -->
```shell
$ sncast \
    account import-starkli \
    --network sepolia \
    --name alice \
    --account-file account.json \
    --keystore keystore.json \
    --keystore-password-env ALICE_KEYSTORE_PASSWORD
```

The conversion preserves the starkli account metadata and references the existing encrypted keystore from a V2 signer. The native account is then used with `--account alice`.
>>>>>>> 6159f42a1 (Add `import-starkli` command)
