#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What every artifact publishes about a flaky assertion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FlakyAssertionRecord {
    pub eval_case_id: String,
    pub scenario_id: String,
    pub assertion: String,
    pub attempts: u32,
    pub pass_count: u32,
    pub flakiness_ratio: FlakinessRatio,
}
