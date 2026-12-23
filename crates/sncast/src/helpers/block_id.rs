use anyhow::anyhow;
use clap::builder::{PossibleValue, TypedValueParser, ValueParserFactory};
use clap::error::ErrorKind;
use clap::{Arg, Command};
use starknet_rust::core::types::{BlockId as StarknetBlockId, BlockTag};
use starknet_types_core::felt::Felt;
use std::ffi::OsStr;
use std::str::FromStr;

/// Block identifier passed on the command line: `pre_confirmed`, `latest`, `l1_accepted`,
/// a block hash (0x prefixed) or a block number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockId(StarknetBlockId);

impl FromStr for BlockId {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let block_id = match value {
            "pre_confirmed" => Some(StarknetBlockId::Tag(BlockTag::PreConfirmed)),
            "latest" => Some(StarknetBlockId::Tag(BlockTag::Latest)),
            "l1_accepted" => Some(StarknetBlockId::Tag(BlockTag::L1Accepted)),
            _ if value.starts_with("0x") => Felt::from_hex(value).map(StarknetBlockId::Hash).ok(),
            _ => value.parse::<u64>().map(StarknetBlockId::Number).ok(),
        };

        block_id.map(Self).ok_or_else(|| {
            anyhow!(
                "Incorrect value passed for block_id = {value}. Possible values are `pre_confirmed`, `latest`, `l1_accepted`, block hash (hex) and block number (u64)"
            )
        })
    }
}

impl AsRef<StarknetBlockId> for BlockId {
    fn as_ref(&self) -> &StarknetBlockId {
        &self.0
    }
}

impl From<BlockId> for StarknetBlockId {
    fn from(block_id: BlockId) -> Self {
        block_id.0
    }
}

#[derive(Clone, Debug)]
pub struct BlockIdParser;

impl TypedValueParser for BlockIdParser {
    type Value = BlockId;

    fn parse_ref(
        &self,
        cmd: &Command,
        _arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Self::Value, clap::Error> {
        let value = value
            .to_str()
            .ok_or_else(|| cmd.clone().error(ErrorKind::InvalidUtf8, "invalid UTF-8"))?;
        value
            .parse()
            .map_err(|err: anyhow::Error| cmd.clone().error(ErrorKind::InvalidValue, err))
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            [
                PossibleValue::new("pre_confirmed"),
                PossibleValue::new("latest"),
                PossibleValue::new("l1_accepted"),
                PossibleValue::new("<BLOCK_HASH>"),
                PossibleValue::new("<BLOCK_NUMBER>"),
            ]
            .into_iter(),
        ))
    }
}

impl ValueParserFactory for BlockId {
    type Parser = BlockIdParser;

    fn value_parser() -> Self::Parser {
        BlockIdParser
    }
}

#[cfg(test)]
mod tests {
    use super::BlockId;
    use starknet_rust::core::types::{BlockId as StarknetBlockId, BlockTag};
    use starknet_types_core::felt::Felt;
    use test_case::test_case;

    #[test_case("pre_confirmed", StarknetBlockId::Tag(BlockTag::PreConfirmed); "pre_confirmed tag")]
    #[test_case("latest", StarknetBlockId::Tag(BlockTag::Latest); "latest tag")]
    #[test_case("l1_accepted", StarknetBlockId::Tag(BlockTag::L1Accepted); "l1_accepted tag")]
    #[test_case("0x0", StarknetBlockId::Hash(Felt::ZERO); "block hash")]
    #[test_case("0", StarknetBlockId::Number(0); "block number")]
    fn test_valid_block_id(value: &str, expected: StarknetBlockId) {
        let block_id: StarknetBlockId = value.parse::<BlockId>().unwrap().into();
        assert_eq!(block_id, expected);
    }

    #[test_case("mariusz"; "invalid value")]
    #[test_case("0xmariusz"; "invalid block hash")]
    fn test_invalid_block_id(value: &str) {
        let err = value.parse::<BlockId>().unwrap_err();
        assert!(err.to_string().contains(&format!(
            "Incorrect value passed for block_id = {value}. Possible values are `pre_confirmed`, `latest`, `l1_accepted`, block hash (hex) and block number (u64)"
        )));
    }
}
