#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CrossIterationSection {
    pub previous_report_id: String,
    pub previous_iteration: u32,
    pub newly_always_pass: Vec<AssertionStabilityRecord>,
    pub no_longer_always_pass: Vec<AssertionStabilityRecord>,
    pub newly_always_fail: Vec<AssertionStabilityRecord>,
    pub no_longer_always_fail: Vec<AssertionStabilityRecord>,
}
