use foundry_ui::styling::OutputBuilder;
use primitive_types::U256;
use serde::Serialize;
use starknet_rust::core::types::PriceUnit;

use crate::helpers::devnet::serde::serialize_u256;
use crate::{helpers::token::TokenUnit, response::cast_message::SncastCommandMessage};

#[derive(Debug, Serialize)]
pub struct GetResponse {
    #[serde(serialize_with = "serialize_u256")]
    pub amount: U256,
    pub token: PriceUnit,
}

impl SncastCommandMessage for GetResponse {
    fn text(&self) -> String {
        OutputBuilder::new()
            .field(
                "Balance",
                &format!("{} {}", self.amount, TokenUnit::from(self.token)),
            )
            .build()
    }
}
