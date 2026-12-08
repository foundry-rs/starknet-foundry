use crate::package_tests::TestCase;
use crate::package_tests::per_block::{strip_block_suffix, strip_partial_block_suffix};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameFilter {
    All,
    Match(String),
    ExactMatch(String),
}

impl NameFilter {
    #[must_use]
    pub fn from_flags(test_name_filter: Option<String>, exact_match: bool) -> Self {
        if exact_match {
            Self::ExactMatch(
                test_name_filter
                    .expect("Argument test_name_filter cannot be None with exact_match"),
            )
        } else if let Some(name) = test_name_filter {
            Self::Match(name)
        } else {
            Self::All
        }
    }

    #[must_use]
    pub fn matches(&self, sanitized_name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Match(filter) => sanitized_name.contains(filter),
            Self::ExactMatch(name) => sanitized_name == name,
        }
    }

    /// Whether the test may match the filter once it is split per block (see
    /// [`crate::package_tests::per_block`]). That is only known after its config is collected,
    /// so it also accepts tests that match after adding `_block_<N>` to their names.
    #[must_use]
    pub fn may_match_before_split_per_block(&self, sanitized_name: &str) -> bool {
        if self.matches(sanitized_name) {
            return true;
        }

        match self {
            Self::All => true,
            // The filter can start anywhere in the test name, but has to reach its end.
            Self::Match(filter) => strip_partial_block_suffix(filter)
                .is_some_and(|base| sanitized_name.ends_with(base)),
            Self::ExactMatch(name) => strip_block_suffix(name) == Some(sanitized_name),
        }
    }
}

/// Result of filtering a test case.
#[derive(Debug)]
pub enum FilterResult {
    /// Test case should be included.
    Included,
    /// Test case should be excluded for the given reason.
    Excluded(ExcludeReason),
}

/// Reason for excluding a test case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcludeReason {
    /// Test case is ignored.
    Ignored,
    /// Test case is excluded from the current partition.
    ExcludedFromPartition,
}

pub trait TestCaseFilter {
    fn filter<T>(&self, test_case: &TestCase<T>) -> FilterResult
    where
        T: TestCaseIsIgnored;
}

pub trait TestCaseIsIgnored {
    fn is_ignored(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::NameFilter;

    #[test]
    fn name_filter_all_matches_everything() {
        assert!(NameFilter::All.matches("any::test"));
    }

    #[test]
    fn name_filter_match_uses_substring_matching() {
        assert!(NameFilter::Match("selected".to_string()).matches("pkg::selected_test"));
        assert!(!NameFilter::Match("other".to_string()).matches("pkg::selected_test"));
    }

    #[test]
    fn name_filter_exact_match_uses_equality() {
        assert!(NameFilter::ExactMatch("pkg::test".to_string()).matches("pkg::test"));
        assert!(!NameFilter::ExactMatch("pkg::test".to_string()).matches("pkg::test_case"));
    }

    #[test]
    fn name_filter_may_match_test_before_split_per_block() {
        let matches = |filter: &str| {
            NameFilter::Match(filter.to_string()).may_match_before_split_per_block("pkg::foo")
        };

        assert!(matches("foo"));
        assert!(matches("foo_block_12"));
        assert!(matches("oo_block_"));
        assert!(matches("_block_1"));
        assert!(!matches("fo_block_12"));
        assert!(!matches("foo_block_12x"));
        assert!(!matches("bar_block_12"));

        let exact = |filter: &str| {
            NameFilter::ExactMatch(filter.to_string()).may_match_before_split_per_block("pkg::foo")
        };

        assert!(exact("pkg::foo"));
        assert!(exact("pkg::foo_block_12"));
        assert!(!exact("pkg::foo_block_"));
        assert!(!exact("foo_block_12"));
    }
}
