#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A human reviewer's verdict on one grader's call, for the grader-agreement report.
///
/// `pass`/`fail` rather than a bool, so a `feedback.json` a reviewer reads without the
/// schema in hand still says what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HumanVerdict {
    Pass,
    Fail,
}

impl HumanVerdict {
    pub fn passed(self) -> bool {
        matches!(self, HumanVerdict::Pass)
    }
}

impl std::fmt::Display for HumanVerdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HumanVerdict::Pass => write!(f, "pass"),
            HumanVerdict::Fail => write!(f, "fail"),
        }
    }
}
