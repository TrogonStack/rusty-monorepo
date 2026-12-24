#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which assertion, on which case, under which arm.
///
/// The case is part of the key because two cases are free to word an assertion the same
/// way. Keyed on the text alone, a check that always holds for one case and always fails
/// for another is published as a single check that flips.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssertionKey {
    pub(super) eval_case_id: String,
    pub(super) scenario: ScenarioKind,
    pub(super) assertion: String,
}

impl AssertionKey {
    /// Refuses an assertion with nothing written on it, which cannot be told apart from
    /// any other unnamed assertion on the same case.
    pub fn parse(eval_case_id: &str, scenario: ScenarioKind, assertion: &str) -> Result<Self, String> {
        let assertion = assertion.trim();
        if assertion.is_empty() {
            return Err("an assertion with no text names no check".to_string());
        }
        Ok(Self {
            eval_case_id: eval_case_id.to_string(),
            scenario,
            assertion: assertion.to_string(),
        })
    }

    pub fn eval_case_id(&self) -> &str {
        &self.eval_case_id
    }

    pub fn scenario(&self) -> ScenarioKind {
        self.scenario
    }

    pub fn assertion(&self) -> &str {
        &self.assertion
    }
}
