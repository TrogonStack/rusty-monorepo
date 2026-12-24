#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, JsonSchema)]
pub struct ScalingDelta {
    pub weaker_pass_rate: f64,
    pub stronger_pass_rate: f64,
    pub pass_rate_delta: f64,
    pub pass_rate_delta_interval: Interval,
}
