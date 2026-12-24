#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Default, JsonSchema)]
pub struct DurationStats {
    pub mean: f64,
    pub p50: u64,
    pub p95: u64,
    pub total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stddev: Option<f64>,
    /// Present once the draws clear `SampleFloor::dispersion()`; a group any smaller has
    /// nothing to measure its own spread against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mad: Option<f64>,
}
