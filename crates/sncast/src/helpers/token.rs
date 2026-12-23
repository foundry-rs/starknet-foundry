use clap::ValueEnum;
use serde::Serialize;
use starknet_rust::{core::types::PriceUnit, macros::felt};
use starknet_types_core::felt::Felt;

const STRK_CONTRACT_ADDRESS: Felt =
    felt!("0x04718f5a0fc34cc1af16a1cdee98ffb20c31f5cd61d6ab07201858f4287c938d");

const ETH_CONTRACT_ADDRESS: Felt =
    felt!("0x049d36570d4e46f48e99674bd3fcc84644ddd6b96f7c741b1562b82f9e004dc7");

#[derive(Default, Clone, Copy, Debug, ValueEnum, strum_macros::Display)]
#[strum(serialize_all = "lowercase")]
pub enum Token {
    #[default]
    Strk,
    Eth,
}

impl Token {
    #[must_use]
    pub fn contract_address(&self) -> Felt {
        match self {
            Token::Strk => STRK_CONTRACT_ADDRESS,
            Token::Eth => ETH_CONTRACT_ADDRESS,
        }
    }

    #[must_use]
    pub fn as_token_unit(&self) -> TokenUnit {
        match self {
            Token::Strk => TokenUnit::Fri,
            Token::Eth => TokenUnit::Wei,
        }
    }
}

impl From<Token> for PriceUnit {
    fn from(value: Token) -> Self {
        match value {
            Token::Strk => Self::Fri,
            Token::Eth => Self::Wei,
        }
    }
}

impl From<PriceUnit> for TokenUnit {
    fn from(value: PriceUnit) -> Self {
        match value {
            PriceUnit::Wei => Self::Wei,
            PriceUnit::Fri => Self::Fri,
        }
    }
}

// Smallest non-divisible unit of the token.
#[derive(Serialize, Clone, Copy, Debug, ValueEnum, strum_macros::Display)]
#[strum(serialize_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum TokenUnit {
    Fri,
    Wei,
}
