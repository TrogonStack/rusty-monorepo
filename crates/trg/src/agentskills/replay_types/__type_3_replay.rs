#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Replay {
    Exported {
        /// Absent when every run was traced live and only their grading was replayed.
        suite: Option<SpanReference>,
        runs: Vec<ReplayedRun>,
        skipped_runs: Vec<String>,
        /// Runs traced live whose grading never was, replayed into the live run's trace;
        /// `span` is where the replayed `grade run` landed.
        live_run_grades: Vec<ReplayedRun>,
        /// Runs whose grading already has a live trace, so their evaluation events are
        /// not sent a second time.
        skipped_grades: Vec<String>,
    },
    /// Every run and every grade already has a live trace, or the report has no runs.
    NothingToReplay {
        skipped_runs: Vec<String>,
        skipped_grades: Vec<String>,
    },
    /// No trace exporter is configured, so nothing was sent anywhere.
    TracingOff,
}
