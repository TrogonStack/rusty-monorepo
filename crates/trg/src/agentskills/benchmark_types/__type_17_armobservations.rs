#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What one side of a `ScenarioDelta` drew.
///
/// `runs` is always available and always means something, so it is always published.
/// A spread is not: duration is the only metric here still carrying its raw per-run
/// values at the point a delta is built, so it is the only one that can honestly offer
/// one, and only once the arm clears the floor `Dispersion` needs to describe itself.
/// Pass rates and cost are already pooled sums by then, with no per-draw distribution
/// left to measure.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
pub struct ArmObservations {
    pub runs: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_median_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_mad_ms: Option<f64>,
}
