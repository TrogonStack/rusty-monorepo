#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct EvalScenarioAttemptRow {
    pub eval_case_id: String,
    pub scenario_id: String,
    pub attempt_count: u32,
    pub pass_rate: AttemptPassRateStats,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flaky_assertions: Vec<String>,
}
