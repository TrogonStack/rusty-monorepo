#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MetricOutlier {
    pub run_id: String,
    pub eval_case_id: String,
    pub scenario_id: String,
    pub attempt: u32,
    pub value: u64,
    pub median: f64,
    pub mad: f64,
}
