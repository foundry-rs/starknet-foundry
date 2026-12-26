# Verifying Contracts

## Overview

Starknet Foundry `sncast` supports verifying Cairo contract classes with the `sncast verify` command by submitting the source code to a selected verification provider. Verification provides transparency, making the code accessible to users and aiding debugging tools.

The verification provider guarantees that the submitted source code aligns with the deployed contract class on the network by compiling the source code into Sierra bytecode and comparing it with the network-deployed Sierra bytecode.

For detailed CLI description, see [verify command reference](../appendix/sncast/verify.md).

> ⚠️ **Warning**
> Review the selected provider's publication policy before submitting source.
> Starkscan keeps it private unless you explicitly pass `--publish-source`.

## Verification Providers

### Starkloupe

Starkloupe (formerly Walnut) is a tool for step-by-step debugging of Starknet transactions. You can learn more about Starkloupe here [app.starkloupe.co](https://app.starkloupe.co). Note that Starkloupe requires you to specify the Starknet version in your `Scarb.toml` config file.

### Starkscan

Starkscan verifies locked Scarb builds against finalized Mainnet class declarations.
Install its released client once with `npm install --global @starkscan/cli@0.7.2`
and make `starkscan` available on `PATH`. `sncast` uses that client for source
packaging, locked dependency material and authenticated submission.
Use Linux or macOS; on Windows, follow the [WSL installation guide](../getting-started/installation.md#windows).

Set `STARKSCAN_API_KEY` in your environment using a workspace key from
[Starkscan API keys](https://starkscan.co/settings/api-keys). Never pass the key
as an argument or put it in `snfoundry.toml`.

```shell
sncast verify \
    --class-hash 0x… \
    --contract-name Distributor \
    --verifier starkscan \
    --network mainnet \
    --publish-source
```

`--publish-source` is optional. Include it only when you own the source or have
permission to publish it. It accepts the source-publication terms in
[Starkscan's Terms of Use, section 3.6](https://starkscan.co/terms).
Public files may be copied permanently. Without this flag, the source uses
private intake and never becomes public merely because verification succeeds.

The adapter requires the `release` Scarb profile and selects an explicitly
supported compiler policy, including Scarb 2.22.0 / Sierra 1.10.0. Unknown
compiler versions fail locally. Hosted verification currently supports Mainnet
only; selecting Sepolia or Devnet fails before any Starkscan submission.

If the selected package declares multiple `[[target.starknet-contract]]`
targets, add `--target-name <name>` to select one explicitly. The target must
belong to that package. Contract matching and packaging use only that target's
artifact index, while the normal package build is retained. Use the full
`--contract-name` module path for ambiguity within the target. The same selector
is available with `declare --verifier starkscan`; it selects the declaration
artifact and the subsequent verification together. It does not select a
different package or silently merge artifacts from different targets.

You confirm the files in the prepared archive, not a second scan of a changing
workspace. Submission is asynchronous and does not mean a class is verified.
Use the printed `starkscan --chain SN_MAIN verify status <job-id>` command to
check the terminal result. Only exact success admits a verification receipt.
Source publication is a separate asynchronous step after exact success. Its
availability is controlled separately by Starkscan; the service rejects an
opt-in request when publication is disabled.

If submission fails after a job may have been created, `sncast` preserves the
private prepared files and prints their directory and retry key. Check the job
state first when the job ID is known. If the creation response was lost and
no job ID is available, replay the identical package with the same retry key.
Local client output is limited to 4 MiB per stream; an output-limit or timeout
failure has these same recovery requirements and never triggers an automatic retry.
Preserve `--publish-source` when the original request included it; changing
that choice changes the request. Do not create a second job to probe it.
See the [verification guide](https://starkscan.co/docs/api/contract-verification)
for recovery, signed receipts and source publication.

### Voyager

[Voyager](https://voyager.online) is a Starknet block explorer that provides contract verification services. It allows you to verify your contracts and make their source code publicly available on the explorer. Voyager supports both mainnet and testnet (Sepolia) networks.

## Examples

First, ensure that you have created a `Scarb.toml` file for your contract (it should be present in the project directory or one of its parent directories). Make sure the contract has already been deployed on the network.

### Using Starkloupe

<!-- TODO(#4225) -->
<!-- { "ignored": true, "ignored_output": true, "replace_network": false } -->
```shell
$ sncast \
    verify \
    --class-hash 0x031966c9fe618bcee61d267750b9d46e3d71469e571e331f35f0ca26efe306dc \
    --contract-name SimpleBalance \
    --verifier starkloupe \
    --network sepolia
```

<details>
<summary>Output:</summary>

```shell

    You are about to submit the entire workspace code to the third-party verifier at starkloupe.

    Important: Make sure your project does not include sensitive information like private keys.

    Are you sure you want to proceed? (Y/n): Y

Success: Verification completed

Contract successfully verified
```

</details>

### Using Voyager

<!-- TODO(#4225) -->
<!-- { "ignored": true, "ignored_output": true, "replace_network": false } -->
```shell
$ sncast \
    verify \
    --class-hash 0x031966c9fe618bcee61d267750b9d46e3d71469e571e331f35f0ca26efe306dc \
    --contract-name SimpleBalance \
    --verifier voyager \
    --network sepolia
```

<details>
<summary>Output:</summary>

```shell

    You are about to submit the entire workspace code to the third-party verifier at voyager.

    Important: Make sure your project's Scarb.toml does not include sensitive information like private keys.

    Are you sure you want to proceed? (Y/n): Y

Success: Verification completed

SimpleBalance submitted for verification, you can query the status at: https://sepolia-api.voyager.online/beta/class-verify/job/[..]
```

</details>
<br>

> 📝 **Note**
> Contract name is a part after the `mod` keyword in your contract file. It may differ from package name defined in `Scarb.toml` file.

> 📝 **Note**
> `--contract-name` also accepts a module tree path such as `hello_sncast::contracts::HelloSncast` or `contracts::HelloSncast`.
> Use the full path when more than one contract in the package shares the same contract name.
