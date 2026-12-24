#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A report's runs, together with the assertion ids each eval case declared, so a
/// caller can tell a graded assertion from one that was never scored without
/// re-reading `report.json` itself.
pub(crate) struct LoadedReport {
    pub(crate) runs: Vec<ReportRunRef>,
    pub(crate) assertion_ids_by_case: HashMap<String, Vec<String>>,
}
