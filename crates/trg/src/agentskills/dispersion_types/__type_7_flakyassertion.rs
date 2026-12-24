#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An assertion whose attempts under one key did not agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlakyAssertion {
    pub(super) key: AssertionKey,
    pub(super) tally: AttemptTally,
}

impl FlakyAssertion {
    pub fn key(&self) -> &AssertionKey {
        &self.key
    }

    pub fn tally(&self) -> AttemptTally {
        self.tally
    }

    pub fn into_record(self) -> FlakyAssertionRecord {
        FlakyAssertionRecord {
            eval_case_id: self.key.eval_case_id,
            scenario_id: self.key.scenario.as_str().to_string(),
            assertion: self.key.assertion,
            attempts: self.tally.attempts(),
            pass_count: self.tally.pass_count(),
            flakiness_ratio: self.tally.flakiness_ratio(),
        }
    }
}
