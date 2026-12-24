#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The same subtraction [`ScenarioDelta`] publishes, narrowed to the pass rates and their
/// intervals, so the held-out section can say a skill helped on withheld cases without
/// carrying the duration, token, or cost fields a delta over case content has no bearing on.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct HeldOutDelta {
    pub assertion_pass_rate: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assertion_pass_rate_interval: Option<Interval>,
    pub run_pass_rate: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_pass_rate_interval: Option<Interval>,
}

impl From<&ScenarioDelta> for HeldOutDelta {
    fn from(delta: &ScenarioDelta) -> Self {
        Self {
            assertion_pass_rate: delta.assertion_pass_rate,
            assertion_pass_rate_interval: delta.assertion_pass_rate_interval,
            run_pass_rate: delta.run_pass_rate,
            run_pass_rate_interval: delta.run_pass_rate_interval,
        }
    }
}
