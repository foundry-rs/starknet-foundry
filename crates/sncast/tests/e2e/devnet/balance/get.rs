use super::{ACCOUNT_NO, account_balance};
use crate::helpers::{constants::URL, runner::runner};
use indoc::formatdoc;
use primitive_types::U256;
use sncast::{get_provider, helpers::devnet::provider::DevnetProvider};
use starknet_rust::{core::types::PriceUnit, providers::Provider};
use std::sync::atomic::Ordering::Relaxed;
use url::Url;

#[tokio::test]
async fn get_default_balance() {
    let account_number = ACCOUNT_NO.fetch_add(1, Relaxed);
    let balance = account_balance(account_number, PriceUnit::Fri).await;
    runner(&[
        "--account",
        &format!("devnet-{account_number}"),
        "devnet",
        "--url",
        URL,
        "balance",
        "get",
    ])
    .assert()
    .success()
    .stdout_eq(format!("Balance: {balance} fri\n"));
}

#[tokio::test]
async fn get_default_balance_json() {
    let account_number = ACCOUNT_NO.fetch_add(1, Relaxed);
    let balance = account_balance(account_number, PriceUnit::Fri).await;
    runner(&[
        "--account",
        &format!("devnet-{account_number}"),
        "devnet",
        "--url",
        URL,
        "balance",
        "get",
        "--json",
    ])
    .assert()
    .success()
    .stdout_eq(formatdoc! {r#"
        {{"amount":{balance},"command":"devnet balance get","token":"FRI","type":"response"}}
    "#});
}

#[tokio::test]
async fn get_balance_eth() {
    let account_number = ACCOUNT_NO.fetch_add(1, Relaxed);
    let balance = account_balance(account_number, PriceUnit::Wei).await;
    runner(&[
        "--account",
        &format!("devnet-{account_number}"),
        "devnet",
        "--url",
        URL,
        "balance",
        "get",
        "--token",
        "eth",
    ])
    .assert()
    .success()
    .stdout_eq(format!("Balance: {balance} wei\n"));
}

#[tokio::test]
async fn get_balance_at() {
    let account_number = ACCOUNT_NO.fetch_add(1, Relaxed);
    let devnet = DevnetProvider::new(URL);
    let accounts = devnet.get_predeployed_accounts().await.unwrap();
    let address = accounts[usize::from(account_number - 1)].address;
    let provider = get_provider(&Url::parse(URL).unwrap()).unwrap();
    let block_number = provider.block_hash_and_number().await.unwrap().block_number;
    let balance = devnet
        .get_account_balance(address, Some(PriceUnit::Fri), None)
        .await
        .unwrap()
        .amount;

    let amount = U256::from(25_u64);
    let mint = devnet
        .mint(address, amount, Some(PriceUnit::Fri))
        .await
        .unwrap();
    assert_eq!(mint.new_balance, balance + amount);

    runner(&[
        "--account",
        &format!("devnet-{account_number}"),
        "devnet",
        "--url",
        URL,
        "balance",
        "get",
        "--block-id",
        &block_number.to_string(),
    ])
    .assert()
    .success()
    .stdout_eq(format!("Balance: {balance} fri\n"));
}
