#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFeedbackEntry {
    pub run_id: String,
    pub eval_case_id: String,
    pub scenario_id: ScenarioKind,
    pub source_path: String,
    pub feedback: FeedbackDocument,
}
