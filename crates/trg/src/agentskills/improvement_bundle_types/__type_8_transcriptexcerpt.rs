#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct TranscriptExcerpt {
    pub run_id: String,
    pub eval_case_id: String,
    pub eval_slug: String,
    pub scenario_id: ScenarioKind,
    pub path: String,
    pub total_lines: usize,
    pub truncated: bool,
    pub head: Vec<String>,
    pub tail: Vec<String>,
}
