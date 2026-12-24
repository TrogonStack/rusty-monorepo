#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct WorkspaceCheckReport {
    pub grading_files: usize,
    pub timing_files: usize,
    /// Scored results only: results the runner could not answer are counted in
    /// `unsupported_assertions`, results that presuppose the skill in
    /// `excluded_assertions`, and neither reaches `pass_rate`.
    pub assertion_results: usize,
    pub passed_assertions: usize,
    pub failed_assertions: usize,
    #[serde(default)]
    pub unsupported_assertions: usize,
    #[serde(default)]
    pub excluded_assertions: usize,
    #[serde(default)]
    pub ungraded_assertions: usize,
    /// `null` when the workspace produced no scored assertion at all, so an
    /// unobservable runner is not reported as a total failure.
    pub pass_rate: Option<f64>,
}
