#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every assertion outcome a pass observed, waiting to be asked which keys disagreed.
#[derive(Debug, Clone, Default)]
pub struct FlakinessLedger {
    pub(super) observations: BTreeMap<AssertionKey, BTreeMap<u32, bool>>,
}

impl FlakinessLedger {
    pub fn observe(&mut self, key: AssertionKey, attempt: u32, passed: bool) {
        self.observations.entry(key).or_default().insert(attempt, passed);
    }

    pub fn flaky_assertions(&self) -> Vec<FlakyAssertion> {
        self.observations
            .iter()
            .filter_map(|(key, attempts)| {
                let pass_count = attempts.values().filter(|passed| **passed).count() as u32;
                let tally = AttemptTally::parse(attempts.len() as u32, pass_count).ok()?;
                tally.is_split().then(|| FlakyAssertion {
                    key: key.clone(),
                    tally,
                })
            })
            .collect()
    }

    pub fn flaky_records(&self) -> Vec<FlakyAssertionRecord> {
        self.flaky_assertions()
            .into_iter()
            .map(FlakyAssertion::into_record)
            .collect()
    }
}
