#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether every run recorded against a model config resolved to a known model.
///
/// A report scaffolded before any run has executed cannot yet know what its runs will
/// resolve to, and a runner default that no runner reports back never becomes known at
/// all, so this is recomputed from the runs actually on the bundle rather than assumed at
/// scaffold time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelCaptureStatus {
    /// Every run recorded against this config resolved to a known model.
    Complete,
    /// At least one run recorded against this config has no known model, typically
    /// because no run has executed yet or because one fell back to a runner default.
    ///
    /// `partial` is accepted as an alias so a `report.json` an older build wrote still
    /// loads; the schema and anything this process writes only ever emit `incomplete`.
    #[serde(alias = "partial")]
    Incomplete,
}
