#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct FailedAssertionEntry {
    pub run_id: String,
    pub scenario_id: ScenarioKind,
    pub attempt: u32,
    pub assertion: String,
    pub evidence: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub human_feedback: Option<HumanFeedbackAttachment>,
}
