#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How a panel of judges split on one assertion.
///
/// Recorded so a reader can tell an assertion the judge was sure about from one it was
/// divided on. A divided panel is a statement about the assertion, not about the run: it
/// says the material admits both readings, which is a prompt to write the assertion more
/// precisely rather than to go looking at the skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JudgeVoteTally {
    pub passed: u32,
    pub failed: u32,
}

impl JudgeVoteTally {
    pub fn total(self) -> u32 {
        self.passed + self.failed
    }

    pub fn majority_passed(self) -> bool {
        self.passed > self.failed
    }

    pub fn is_unanimous(self) -> bool {
        self.passed == 0 || self.failed == 0
    }
}
