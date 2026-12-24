#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A previous report a scan has already located and parsed, so a caller reads its
/// `report.json` exactly once no matter how many projections of it are needed.
pub struct PreviousReport {
    pub(super) dir: PathBuf,
    pub(super) document: serde_json::Value,
}

impl PreviousReport {
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn drift_snapshot(&self) -> Result<eval_suite_drift::ReportDriftSnapshot> {
        eval_suite_drift::report_drift_snapshot_from_value(&self.document)
    }

    pub(super) fn report_for_summary(&self) -> Result<ReportForSummary> {
        serde_json::from_value(self.document.clone()).map_err(EvalError::from)
    }
}
