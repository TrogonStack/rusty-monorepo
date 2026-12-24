use serde::Deserialize;

use super::benchmark::{bucket_cost, duration_stats, BucketCost, DurationStats, TokenStats};
use super::budget::RunCost;

#[derive(Debug, Clone, Deserialize, Default)]
pub(crate) struct TimingFileInput {
    #[serde(default)]
    pub(crate) duration_ms: Option<u64>,
    #[serde(default)]
    pub(crate) total_tokens: Option<u64>,
    #[serde(default)]
    pub(crate) input_tokens: Option<u64>,
    #[serde(default)]
    pub(crate) output_tokens: Option<u64>,
    #[serde(default)]
    pub(crate) cost: Option<RunCost>,
    /// Written by every release before a run's cost said which harness could not price
    /// it. Read as a priced run, because only a harness that prices its runs ever wrote
    /// a number here.
    #[serde(default)]
    pub(crate) cost_usd: Option<f64>,
}

impl TimingFileInput {
    pub(crate) fn cost(&self) -> Option<RunCost> {
        self.cost
            .clone()
            .or_else(|| self.cost_usd.map(|usd| RunCost::Priced { usd }))
    }
}

#[path = "arm_timing_types/__type_1_armtiming.rs"]
mod __type_1_armtiming;
pub use self::__type_1_armtiming::ArmTiming;

fn sum(values: &[u64]) -> Option<u64> {
    match values.is_empty() {
        true => None,
        false => Some(values.iter().sum()),
    }
}

fn as_readings(values: &[u64]) -> Vec<f64> {
    values.iter().map(|value| *value as f64).collect()
}
