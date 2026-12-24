#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TokenOutlierRecord {
    pub eval_case_id: String,
    pub scenario_id: String,
    pub attempt: u32,
    pub total_tokens: u64,
    pub median_tokens: f64,
    pub mad_tokens: f64,
}
