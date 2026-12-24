#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct IterationComparison {
    pub current_iteration_id: String,
    pub previous_iteration_id: String,
    pub by_scenario: BTreeMap<String, ScenarioDelta>,
}
