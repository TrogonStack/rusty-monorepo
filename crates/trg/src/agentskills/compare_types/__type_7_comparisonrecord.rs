#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ComparisonRecord {
    pub eval_case_id: String,
    pub pair: ScenarioPairRecord,
    pub mapping: BlindLabelMapping,
    pub winner: ComparisonWinner,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner_scenario: Option<ScenarioKind>,
    pub evidence: String,
    pub rubric: Vec<String>,
    pub judge: ComparisonJudgeMetadata,
}
