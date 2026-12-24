#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ReportRunRef {
    pub(crate) id: String,
    pub(crate) eval_case_id: String,
    pub(crate) scenario_id: ScenarioKind,
    pub(crate) paths: ReportRunPaths,
}
