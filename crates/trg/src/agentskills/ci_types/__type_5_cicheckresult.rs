#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CiCheckResult {
    pub passed: bool,
    pub violations: Vec<CiViolation>,
    pub metrics: ReportMetrics,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_metrics: Option<ReportMetrics>,
}
