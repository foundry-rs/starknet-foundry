use crate::helpers::constants::URL;
use primitive_types::U256;
use sncast::helpers::devnet::provider::DevnetProvider;
use starknet_rust::core::types::PriceUnit;
use std::sync::atomic::AtomicU8;

mod get;
mod mint;

static ACCOUNT_NO: AtomicU8 = AtomicU8::new(21);

async fn account_balance(account_number: u8, unit: PriceUnit) -> U256 {
    let devnet = DevnetProvider::new(URL);
    let accounts = devnet.get_predeployed_accounts().await.unwrap();
    let address = accounts[usize::from(account_number - 1)].address;
    devnet
        .get_account_balance(address, Some(unit), None)
        .await
        .unwrap()
        .amount
}
