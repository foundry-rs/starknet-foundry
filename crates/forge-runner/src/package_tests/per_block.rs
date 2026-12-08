//! Tests with `#[fork(..., block_numbers: [N1, N2, ...])]` run once per listed block.
//!
//! Such test compiles to a single executable. After its config is collected, it is split into one
//! test case per block, named `<test_name>_block_<N>`, each forking at that block.

use super::with_config::TestCaseWithConfig;
use cheatnet::runtime_extensions::forge_config_extension::config::RawForkConfig;

const BLOCK_SUFFIX: &str = "_block_";
/// Prefix of the suffixes that `snforge_scarb_plugin` adds to names of generated functions,
/// see [`super::with_config_resolved::sanitize_test_case_name`].
const INTERNAL_SUFFIX: &str = "__snforge_internal_";

/// Splits a test case into one test case per block if its fork config lists multiple blocks.
/// Other test cases are returned unchanged.
#[must_use]
pub fn split_per_block(test_case: TestCaseWithConfig) -> Vec<TestCaseWithConfig> {
    let Some(per_block) = test_case
        .config
        .fork_config
        .as_ref()
        .and_then(RawForkConfig::split_per_block)
    else {
        return vec![test_case];
    };

    per_block
        .into_iter()
        .map(|(block_number, fork_config)| {
            let mut case = test_case.clone();
            case.name = per_block_test_name(&test_case.name, block_number);
            case.config.fork_config = Some(fork_config);
            case
        })
        .collect()
}

/// Adds `_block_<N>` to the test name, before the internal suffixes so they can still be
/// stripped from it.
fn per_block_test_name(name: &str, block_number: u64) -> String {
    let split_at = name.find(INTERNAL_SUFFIX).unwrap_or(name.len());
    let (name, internal_suffix) = name.split_at(split_at);

    format!("{name}{BLOCK_SUFFIX}{block_number}{internal_suffix}")
}

/// Returns the name of the test that `name` may come from after being split per block,
/// i.e. `name` without the `_block_<N>` suffix.
#[must_use]
pub fn strip_block_suffix(name: &str) -> Option<&str> {
    let (base, number) = name.rsplit_once(BLOCK_SUFFIX)?;

    (!number.is_empty() && is_digits(number)).then_some(base)
}

/// Like [`strip_block_suffix`], but also accepts a suffix with the block number cut short, e.g.
/// `_block_` or `_block_12`. Used for substring filters, which can end anywhere in the number.
#[must_use]
pub fn strip_partial_block_suffix(name: &str) -> Option<&str> {
    let (base, number) = name.rsplit_once(BLOCK_SUFFIX)?;

    is_digits(number).then_some(base)
}

fn is_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expected_result::ExpectedTestResult;
    use crate::package_tests::TestDetails;
    use crate::package_tests::with_config::TestCaseConfig;
    use cheatnet::runtime_extensions::forge_config_extension::config::{
        BlockId, InlineForEachBlockForkConfig, InlineForkConfig, RawForkConfig,
    };
    use url::Url;

    fn test_case(name: &str, fork_config: Option<RawForkConfig>) -> TestCaseWithConfig {
        TestCaseWithConfig {
            test_details: TestDetails {
                sierra_entry_point_statement_idx: 0,
                parameter_types: vec![],
            },
            name: name.to_string(),
            config: TestCaseConfig {
                available_gas: None,
                ignored: false,
                expected_result: ExpectedTestResult::Success,
                fork_config,
                fuzzer_config: None,
                disable_predeployed_contracts: false,
            },
        }
    }

    #[test]
    fn splits_test_with_block_numbers() {
        let url = Url::parse("http://example.com").unwrap();
        let case = test_case(
            "pkg::tests::foo__snforge_internal_test_generated",
            Some(RawForkConfig::InlineForEachBlock(
                InlineForEachBlockForkConfig {
                    url: url.clone(),
                    block_numbers: vec![1, 23],
                },
            )),
        );

        let split = split_per_block(case);

        let split: Vec<_> = split
            .into_iter()
            .map(|case| (case.name, case.config.fork_config))
            .collect();
        let inline = |number| {
            Some(RawForkConfig::Inline(InlineForkConfig {
                url: url.clone(),
                block: BlockId::BlockNumber(number),
            }))
        };
        assert_eq!(
            split,
            vec![
                (
                    "pkg::tests::foo_block_1__snforge_internal_test_generated".to_string(),
                    inline(1)
                ),
                (
                    "pkg::tests::foo_block_23__snforge_internal_test_generated".to_string(),
                    inline(23)
                ),
            ]
        );
    }

    #[test]
    fn does_not_split_other_tests() {
        let case = test_case("pkg::tests::foo__snforge_internal_test_generated", None);

        let split = split_per_block(case);

        assert_eq!(split.len(), 1);
        assert_eq!(
            split[0].name,
            "pkg::tests::foo__snforge_internal_test_generated"
        );
        assert_eq!(split[0].config.fork_config, None);
    }

    #[test]
    fn per_block_name() {
        assert_eq!(per_block_test_name("pkg::foo_1", 5), "pkg::foo_1_block_5");
        assert_eq!(
            per_block_test_name(
                "pkg::foo__snforge_internal_fuzzer_generated__snforge_internal_test_generated",
                5
            ),
            "pkg::foo_block_5__snforge_internal_fuzzer_generated__snforge_internal_test_generated"
        );
    }

    #[test]
    fn strips_block_suffix() {
        assert_eq!(strip_block_suffix("pkg::foo_block_12"), Some("pkg::foo"));
        assert_eq!(strip_block_suffix("pkg::foo_block_"), None);
        assert_eq!(strip_block_suffix("pkg::foo_block_x"), None);
        assert_eq!(strip_block_suffix("pkg::foo"), None);

        assert_eq!(strip_partial_block_suffix("foo_block_"), Some("foo"));
        assert_eq!(strip_partial_block_suffix("foo_block_1"), Some("foo"));
        assert_eq!(strip_partial_block_suffix("_block_1"), Some(""));
        assert_eq!(strip_partial_block_suffix("foo_block_1a"), None);
    }
}
