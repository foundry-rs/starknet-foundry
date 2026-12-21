use super::{ACCOUNT_NO, account_balance};
use crate::helpers::{constants::URL, runner::runner};
use indoc::formatdoc;
use primitive_types::U256;
use starknet_rust::core::types::PriceUnit;
use std::sync::atomic::Ordering::Relaxed;

const MINT_AMOUNT: u128 = 25;

#[tokio::test]
async fn mint_default_balance() {
    let account_number = ACCOUNT_NO.fetch_add(1, Relaxed);
    let expected = account_balance(account_number, PriceUnit::Fri).await + U256::from(MINT_AMOUNT);
    runner(&[
        "--account",
        &format!("devnet-{account_number}"),
        "devnet",
        "--url",
        URL,
        "balance",
        "mint",
        &MINT_AMOUNT.to_string(),
    ])
    .assert()
    .success()
    .stdout_eq(formatdoc! {"
        New Balance:      {expected} fri
        Transaction Hash: 0x[..]
    "});
}

#[tokio::test]
async fn mint_default_balance_json() {
    let account_number = ACCOUNT_NO.fetch_add(1, Relaxed);
    let expected = account_balance(account_number, PriceUnit::Fri).await + U256::from(MINT_AMOUNT);
    runner(&[
        "--account",
        &format!("devnet-{account_number}"),
        "devnet",
        "--url",
        URL,
        "balance",
        "mint",
        &MINT_AMOUNT.to_string(),
        "--json",
    ])
    .assert()
    .success()
    .stdout_eq(formatdoc! {r#"
        {{"command":"devnet balance mint","new_balance":{expected},"token":"FRI","tx_hash":"0x[..]","type":"response"}}
    "#});
}

#[tokio::test]
async fn mint_balance_eth() {
    let account_number = ACCOUNT_NO.fetch_add(1, Relaxed);
    let expected = account_balance(account_number, PriceUnit::Wei).await + U256::from(MINT_AMOUNT);
    runner(&[
        "--account",
        &format!("devnet-{account_number}"),
        "devnet",
        "--url",
        URL,
        "balance",
        "mint",
        &MINT_AMOUNT.to_string(),
        "--token",
        "eth",
    ])
    .assert()
    .success()
    .stdout_eq(formatdoc! {"
        New Balance:      {expected} wei
        Transaction Hash: 0x[..]
    "});
}
