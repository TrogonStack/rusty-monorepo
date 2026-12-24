#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether the eval suite is the same one the previous iteration ran, which the
/// keep-or-revert verdict below depends on: a pass-rate change against a suite that
/// gained or lost cases is not a change in the skill.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SuiteComparison {
    SameSuite,
    DifferentSuites {
        current_suite_hash: String,
        previous_suite_hash: String,
    },
}
