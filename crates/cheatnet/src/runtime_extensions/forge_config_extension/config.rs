use conversions::{byte_array::ByteArray, serde::deserialize::CairoDeserialize};
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor},
};
use starknet_api::execution_resources::{GasAmount, GasVector};
use starknet_types_core::felt::Felt;
use std::str::FromStr;
use std::{fmt, num::NonZeroU32};
use url::Url;
// available gas

#[derive(Debug, Clone, Copy, CairoDeserialize, PartialEq)]
pub struct RawAvailableResourceBoundsConfig {
    pub l1_gas: usize,
    pub l1_data_gas: usize,
    pub l2_gas: usize,
}

impl RawAvailableResourceBoundsConfig {
    #[must_use]
    pub fn to_gas_vector(&self) -> GasVector {
        GasVector {
            l1_gas: GasAmount(self.l1_gas as u64),
            l1_data_gas: GasAmount(self.l1_data_gas as u64),
            l2_gas: GasAmount(self.l2_gas as u64),
        }
    }

    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.to_gas_vector() == GasVector::ZERO
    }
}

// fork

#[derive(Debug, Clone, CairoDeserialize, PartialEq)]
pub enum BlockId {
    BlockTag,
    BlockHash(Felt),
    BlockNumber(u64),
}

impl<'de> Deserialize<'de> for BlockId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct BlockIdVisitor;

        impl<'de> Visitor<'de> for BlockIdVisitor {
            type Value = BlockId;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a map with exactly one of: tag, hash, or number")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut block_id = None;

                while let Some(key) = map.next_key::<String>()? {
                    if block_id.is_some() {
                        return Err(de::Error::custom(
                            "block_id must contain exactly one key: 'tag', 'hash', or 'number'",
                        ));
                    }

                    block_id = Some(match key.as_str() {
                        "tag" => {
                            let tag = map.next_value::<String>()?;
                            if tag != "latest" {
                                return Err(de::Error::custom(
                                    "block_id.tag can only be equal to latest",
                                ));
                            }
                            BlockId::BlockTag
                        }
                        "hash" => BlockId::BlockHash(
                            Felt::from_str(&map.next_value::<String>()?)
                                .map_err(de::Error::custom)?,
                        ),
                        "number" => BlockId::BlockNumber(
                            map.next_value::<String>()?
                                .parse()
                                .map_err(de::Error::custom)?,
                        ),
                        unknown => {
                            return Err(de::Error::unknown_field(
                                unknown,
                                &["tag", "hash", "number"],
                            ));
                        }
                    });
                }

                block_id.ok_or_else(|| de::Error::missing_field("block_id"))
            }
        }

        deserializer.deserialize_map(BlockIdVisitor)
    }
}

#[derive(Debug, Clone, CairoDeserialize, PartialEq)]
pub struct InlineForkConfig {
    pub url: Url,
    pub block: BlockId,
}

#[derive(Debug, Clone, CairoDeserialize, PartialEq)]
pub struct OverriddenForkConfig {
    pub name: ByteArray,
    pub block: BlockId,
}

#[derive(Debug, Clone, CairoDeserialize, PartialEq)]
pub struct InlineForEachBlockForkConfig {
    pub url: Url,
    pub block_numbers: Vec<u64>,
}

#[derive(Debug, Clone, CairoDeserialize, PartialEq)]
pub struct OverriddenForEachBlockForkConfig {
    pub name: ByteArray,
    pub block_numbers: Vec<u64>,
}

#[derive(Debug, Clone, CairoDeserialize, PartialEq)]
pub enum RawForkConfig {
    /// `#[fork(url: ..., block_number: ...)]` (or `block_hash` / `block_tag`), the fork is fully
    /// defined in the attribute.
    Inline(InlineForkConfig),
    /// `#[fork("<name>")]`, the fork is defined in `Scarb.toml` under the given name.
    Named(ByteArray),
    /// `#[fork("<name>", block_number: ...)]` (or `block_hash` / `block_tag`), the fork from
    /// `Scarb.toml` with its block overridden.
    Overridden(OverriddenForkConfig),
    /// `#[fork(url: ..., block_numbers: [...])]`, the test runs once per block.
    InlineForEachBlock(InlineForEachBlockForkConfig),
    /// `#[fork("<name>", block_numbers: [...])]`, the test runs once per block.
    OverriddenForEachBlock(OverriddenForEachBlockForkConfig),
}

impl RawForkConfig {
    /// Splits a config that lists multiple blocks into one single-block config per block,
    /// paired with its block number.
    ///
    /// Returns `None` for non `block_numbers` configs.
    #[must_use]
    pub fn split_per_block(&self) -> Option<Vec<(u64, RawForkConfig)>> {
        match self {
            Self::InlineForEachBlock(InlineForEachBlockForkConfig { url, block_numbers }) => Some(
                block_numbers
                    .iter()
                    .map(|&number| {
                        let config = Self::Inline(InlineForkConfig {
                            url: url.clone(),
                            block: BlockId::BlockNumber(number),
                        });
                        (number, config)
                    })
                    .collect(),
            ),
            Self::OverriddenForEachBlock(OverriddenForEachBlockForkConfig {
                name,
                block_numbers,
            }) => Some(
                block_numbers
                    .iter()
                    .map(|&number| {
                        let config = Self::Overridden(OverriddenForkConfig {
                            name: name.clone(),
                            block: BlockId::BlockNumber(number),
                        });
                        (number, config)
                    })
                    .collect(),
            ),
            Self::Inline(_) | Self::Named(_) | Self::Overridden(_) => None,
        }
    }
}

// fuzzer

#[derive(Debug, Clone, CairoDeserialize, PartialEq)]
pub struct RawFuzzerConfig {
    pub runs: Option<NonZeroU32>,
    pub seed: Option<u64>,
}

// should panic

#[derive(Debug, Clone, CairoDeserialize)]
pub enum ExpectedTupleItem {
    Felt(Felt),
    ByteArray(ByteArray),
}

#[derive(Debug, Clone, CairoDeserialize)]
pub enum Expected {
    ShortString(Felt),
    ByteArray(ByteArray),
    Array(Vec<ExpectedTupleItem>),
    Any,
}

#[derive(Debug, Clone, CairoDeserialize)]
pub struct RawShouldPanicConfig {
    pub expected: Expected,
}

// ignore

#[derive(Debug, Clone, CairoDeserialize)]
pub struct RawIgnoreConfig {
    pub is_ignored: bool,
}

// disable strk predeployment

#[derive(Debug, Clone, CairoDeserialize)]
pub struct RawPredeployedContractsConfig {
    pub is_disabled: bool,
}

// config

#[derive(Debug, Default, Clone)]
pub struct RawForgeConfig {
    pub fork: Option<RawForkConfig>,
    pub available_gas: Option<RawAvailableResourceBoundsConfig>,
    pub ignore: Option<RawIgnoreConfig>,
    pub should_panic: Option<RawShouldPanicConfig>,
    pub fuzzer: Option<RawFuzzerConfig>,
    pub disable_predeployed_contracts: Option<RawPredeployedContractsConfig>,
}
