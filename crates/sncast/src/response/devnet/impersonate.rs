use foundry_ui::styling::OutputBuilder;
use serde::Serialize;
use starknet_rust_crypto::Felt;

use crate::response::cast_message::SncastCommandMessage;

#[derive(Debug, Serialize)]
pub struct ImpersonateResponse {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_address: Option<Felt>,
}

impl SncastCommandMessage for ImpersonateResponse {
    fn text(&self) -> String {
        let scope = if self.account_address.is_some() {
            "Account"
        } else {
            "Automatic"
        };
        let status = if self.enabled { "enabled" } else { "disabled" };

        OutputBuilder::new()
            .success_message(&format!("{scope} impersonation {status}"))
            .if_some(self.account_address.as_ref(), |builder, address| {
                builder.blank_line().felt_field("Account Address", address)
            })
            .build()
    }
}
