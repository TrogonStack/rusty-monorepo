#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct ImprovementBundleDocument {
    pub generated_at: String,
    pub source_report_dir: String,
    pub output_dir: String,
    pub summary: BundleSummary,
    pub eval_suite_drift: EvalSuiteDrift,
    pub failed_assertions: Vec<FailedAssertionGroup>,
    pub human_feedback: Vec<HumanFeedbackGroup>,
    pub human_feedback_summary: HumanFeedbackSectionSummary,
    pub transcript_excerpts: Vec<TranscriptExcerpt>,
    pub held_out: HeldOutSection,
    pub suggested_focus: Vec<String>,
}
