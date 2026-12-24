#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct GradingSummary {
    pub passed: usize,
    pub failed: usize,
    pub total: usize,
    #[serde(default)]
    pub unsupported: usize,
    #[serde(default)]
    pub excluded: usize,
    /// No grader could even attempt these, so they carry no signal either way.
    #[serde(default)]
    pub ungraded: usize,
    /// Over the scored assertions only, so an ungradable property cannot drag a
    /// skill's score down on a runner that simply cannot be observed. `null` when
    /// nothing was scored at all, because no assertion answered is not the same
    /// result as every assertion failed.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub pass_rate: Option<f64>,
}
