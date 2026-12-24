#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct GradeReport {
    pub runs_graded: usize,
    pub assertions_graded: usize,
    pub passed: usize,
    pub failed: usize,
    /// Every assertion no grader could even attempt, mechanical or judge. Sourced
    /// from the same tally as `unsupported` and `excluded` rather than a separate
    /// count, so this can never disagree with what the grading files themselves say.
    pub ungraded: usize,
    #[serde(default)]
    pub unsupported: usize,
    #[serde(default)]
    pub excluded: usize,
    #[serde(default)]
    pub ungraded_assertions: Vec<String>,
    #[serde(default)]
    pub run_statuses: GradedRunStatuses,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judge_independence: Option<JudgeIndependenceWarning>,
}
