#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReportDocument {
    pub report: ReportSection,
    pub suite: SuiteSection,
    pub dimensions: DimensionsSection,
    pub runs: Vec<RunRecord>,
    pub assertion_results: Vec<serde_json::Value>,
    pub summaries: SummariesSection,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub improvement_feedback: Vec<ImprovementFeedbackRecord>,
    pub comparisons: Vec<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iteration_summary: Option<super::super::benchmark::IterationSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget: Option<BudgetReport>,
}
