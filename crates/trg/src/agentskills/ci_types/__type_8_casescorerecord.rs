#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One case's own score, read back from the grading.json it was written to
/// rather than from any cached field, for the same reason the rest of this
/// module recomputes metrics from disk: a report.json that outlived the
/// grading.json it once matched would otherwise report a gate result nothing
/// on disk still backs.
#[derive(Debug, Clone)]
pub struct CaseScoreRecord {
    pub run_id: Option<String>,
    pub workspace: String,
    pub file: String,
    pub case_score: Option<f64>,
}
