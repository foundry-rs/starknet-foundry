use anyhow::Result;
use camino::Utf8PathBuf;
use forge_runner::test_case_summary::AnyTestCaseSummary;
use shared::cache::prepare_cache_dir;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, ErrorKind, Write};

#[derive(Debug, PartialEq, Default, Clone)]
pub struct FailedTestsCache {
    cache_file: Utf8PathBuf,
}

pub(crate) const FILE_WITH_PREV_TESTS_FAILED: &str = ".prev_tests_failed";

impl FailedTestsCache {
    #[must_use]
    pub fn new(cache_dir: &Utf8PathBuf) -> Self {
        Self {
            cache_file: cache_dir.join(FILE_WITH_PREV_TESTS_FAILED),
        }
    }

    pub fn load(&self) -> Result<Vec<FailedTest>> {
        let file = match File::open(&self.cache_file) {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(vec![]),
            Err(err) => Err(err)?,
        };
        let buf: BufReader<File> = BufReader::new(file);

        let tests = buf
            .lines()
            .map(|line| line.map(|line| FailedTest::parse(&line)))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(tests)
    }

    pub fn save_failed_tests(&self, all_failed_tests: &[&AnyTestCaseSummary]) -> Result<()> {
        prepare_cache_dir(self.cache_file.parent().unwrap())?;

        let file = File::create(&self.cache_file)?;

        let mut file = BufWriter::new(file);

        for test in all_failed_tests {
            let failed_test = FailedTest {
                name: test.name().unwrap().to_string(),
                block_number: test.block_number(),
            };

            writeln!(file, "{}", failed_test.to_line())?;
        }
        Ok(())
    }
}

/// A test case that failed in the previous run, as stored in the cache.
#[derive(Debug, PartialEq, Clone)]
pub struct FailedTest {
    pub name: String,
    /// Block of a test run once per block of `#[fork(..., block_numbers: [...])]`,
    /// so that only the blocks that failed are rerun.
    pub block_number: Option<u64>,
}

impl FailedTest {
    /// Stored as `<name>` or `<name> <block_number>`. Test names never contain spaces.
    fn to_line(&self) -> String {
        match self.block_number {
            Some(block_number) => format!("{} {block_number}", self.name),
            None => self.name.clone(),
        }
    }

    fn parse(line: &str) -> Self {
        if let Some((name, block_number)) = line.rsplit_once(' ')
            && let Ok(block_number) = block_number.parse()
        {
            return Self {
                name: name.to_string(),
                block_number: Some(block_number),
            };
        }

        Self {
            name: line.to_string(),
            block_number: None,
        }
    }

    /// An entry without a block (e.g. saved by an older version) matches all blocks of the test.
    #[must_use]
    pub fn matches(&self, name: &str, block_number: Option<u64>) -> bool {
        self.name == name && (self.block_number.is_none() || self.block_number == block_number)
    }
}

#[cfg(test)]
mod tests {
    use super::FailedTest;

    #[test]
    fn failed_test_line_round_trip() {
        for failed_test in [
            FailedTest {
                name: "pkg::tests::plain".to_string(),
                block_number: None,
            },
            FailedTest {
                name: "pkg::tests::per_block".to_string(),
                block_number: Some(54061),
            },
        ] {
            assert_eq!(FailedTest::parse(&failed_test.to_line()), failed_test);
        }
    }

    #[test]
    fn failed_test_without_block_matches_all_blocks() {
        let failed_test = FailedTest::parse("pkg::tests::per_block");

        assert!(failed_test.matches("pkg::tests::per_block", None));
        assert!(failed_test.matches("pkg::tests::per_block", Some(1)));
        assert!(!failed_test.matches("pkg::tests::other", None));
    }

    #[test]
    fn failed_test_with_block_matches_only_that_block() {
        let failed_test = FailedTest::parse("pkg::tests::per_block 2");

        assert!(failed_test.matches("pkg::tests::per_block", Some(2)));
        assert!(!failed_test.matches("pkg::tests::per_block", Some(1)));
    }
}
