#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default)]
pub struct BenchmarkOptions {
    pub failed_runs: FailedRunsMode,
    pub allow_eval_suite_drift: bool,
    pub previous_report_dir: Option<PathBuf>,
    pub headroom_threshold: HeadroomThreshold,
}
