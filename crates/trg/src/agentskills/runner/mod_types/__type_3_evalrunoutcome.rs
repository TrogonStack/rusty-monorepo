#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone)]
pub struct EvalRunOutcome {
    pub status: RunStatus,
    pub failure_kind: Option<&'static str>,
    pub duration_ms: u64,
    pub exit_code: Option<i32>,
    /// What the harness said about this run's tokens, including any field it wrote in a
    /// shape that is not a count. The two travel together so a caller cannot publish the
    /// counts and leave the contradiction behind.
    pub tokens: HarnessTokenUsage,
    pub cost: Option<RunCost>,
    pub final_text: String,
    /// Read-only fixture paths whose staged copy no longer matches its source.
    pub read_only_fixture_violations: Vec<String>,
}

impl EvalRunOutcome {
    pub fn is_transient_failure(&self) -> bool {
        matches!(self.status, RunStatus::Timeout)
            || (matches!(self.status, RunStatus::Failed) && self.failure_kind == Some(FAILURE_KIND_RUNNER))
    }
}
