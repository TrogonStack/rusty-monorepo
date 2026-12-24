#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AssertionStabilityRecord {
    pub eval_case_id: String,
    pub assertion: String,
    pub attempts_observed: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cross_iteration_delta: Option<CrossIterationDelta>,
}
