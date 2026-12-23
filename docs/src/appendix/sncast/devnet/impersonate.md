# `devnet impersonate`

Enable or disable account impersonation on a forked [Devnet](./devnet.md).

## `<ACCOUNT_ADDRESS>`

Required.
Specify an account address in hexadecimal or decimal form, a [configured alias](../../../starknet/aliases.md)
prefixed with `@`, or `auto`.

Select an account that exists on the fork origin and is absent from Devnet's local state.
Use `auto` to impersonate all such accounts.

Prefix the selector with `-` to disable impersonation for that account or turn off automatic impersonation.
