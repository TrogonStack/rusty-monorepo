#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HumanFeedbackSummary {
    pub total_runs: usize,
    pub reviewed_runs: usize,
    pub pending_runs: usize,
    pub by_severity: FeedbackCountBySeverity,
    pub by_category: FeedbackCountByCategory,
}
