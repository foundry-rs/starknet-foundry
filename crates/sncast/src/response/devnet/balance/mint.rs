use foundry_ui::styling::OutputBuilder;
use primitive_types::U256;
use serde::Serialize;
use starknet_rust::core::types::PriceUnit;
use starknet_rust_crypto::Felt;

use crate::{
    helpers::{devnet::serde::serialize_u256, token::TokenUnit},
    response::cast_message::SncastCommandMessage,
};

#[derive(Debug, Serialize)]
pub struct MintResponse {
    #[serde(serialize_with = "serialize_u256")]
    pub new_balance: U256,
    pub token: PriceUnit,
    pub tx_hash: Felt,
}

impl SncastCommandMessage for MintResponse {
    fn text(&self) -> String {
        OutputBuilder::new()
            .field(
                "New Balance",
                &format!("{} {}", self.new_balance, TokenUnit::from(self.token)),
            )
            .felt_field("Transaction Hash", &self.tx_hash)
            .build()
    }
}
