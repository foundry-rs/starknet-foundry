use console::style;
use forge_runner::test_case_summary::AnyTestCaseSummary;
use foundry_ui::Message;
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt::{Display, Write};

#[derive(Serialize)]
pub struct TestsFailureSummaryMessage {
    pub failed_tests: Vec<FailedTest>,
}

#[derive(Serialize)]
pub struct FailedTest {
    pub name: String,
    /// Set only for tests run once per block of `#[fork(..., block_numbers: [...])]`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_number: Option<u64>,
}

impl Display for FailedTest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)?;
        if let Some(block_number) = self.block_number {
            write!(f, " (block: {block_number})")?;
        }
        Ok(())
    }
}

impl TestsFailureSummaryMessage {
    #[must_use]
    pub fn new(all_failed_tests: &[&AnyTestCaseSummary]) -> Self {
        let failed_tests = all_failed_tests
            .iter()
            .map(|any_test_case_summary| FailedTest {
                name: any_test_case_summary.name().unwrap().to_string(),
                block_number: any_test_case_summary.block_number(),
            })
            .collect();

        Self { failed_tests }
    }
}

impl Message for TestsFailureSummaryMessage {
    fn text(&self) -> String {
        if self.failed_tests.is_empty() {
            return String::new();
        }

        let mut failures = "\nFailures:".to_string();
        for failed_test in &self.failed_tests {
            let _ = write!(&mut failures, "\n    {failed_test}");
        }
        style(failures).bold().to_string()
    }

    fn json(&self) -> Value {
        json!(self)
    }
}
