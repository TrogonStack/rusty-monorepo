#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ReportMetrics {
    pub total_runs: usize,
    pub failed_runs: usize,
    pub skipped_runs: usize,
    pub completed_runs: usize,
    pub grading_files: usize,
    pub assertion_results: usize,
    pub passed_assertions: usize,
    pub failed_assertions: usize,
    pub unsupported_assertions: usize,
    pub excluded_assertions: usize,
    pub ungraded_assertions: usize,
    pub pass_rate: Option<f64>,
    pub total_tokens: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub max_duration_ms: u64,
    pub total_duration_ms: u64,
}
