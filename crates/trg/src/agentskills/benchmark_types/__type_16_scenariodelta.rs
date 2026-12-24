#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A subtraction between two arms, with what stood behind each side of it.
///
/// Three draws is the default depth of a cell, and a scenario pools several cells
/// together, so the runs behind an arm are rarely the twelve or twenty a reader might
/// assume a benchmark implies. A delta without `left`/`right` published next to it asks
/// the reader to trust a rounding of two small, unlabeled counts as if it were a finding.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScenarioDelta {
    pub assertion_pass_rate: f64,
    /// The 95% interval the draws behind both arms leave around `assertion_pass_rate`.
    /// An interval that contains zero means these arms have not been told apart, however
    /// large the subtraction above it looks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assertion_pass_rate_interval: Option<Interval>,
    pub run_pass_rate: f64,
    /// The 95% interval around `run_pass_rate`, read the same way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_pass_rate_interval: Option<Interval>,
    pub duration_ms_mean: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens_total: Option<i64>,
    /// Published only when both arms priced every run behind them, because a difference
    /// between two totals that cover different numbers of runs is not a cost difference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// How much longer a left run takes than a right run, in milliseconds, with its 95%
    /// interval. Absent until both arms have at least four timed runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms_shift: Option<Shift>,
    /// The same per-run shift in USD, published only when both arms priced every run, for
    /// the reason `cost_usd` is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd_per_run_shift: Option<Shift>,
    /// How many more input tokens a left run reads than a right run, under the same floor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens_per_run_shift: Option<Shift>,
    /// How many more tokens in all a left run spends than a right run, under the same floor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_tokens_per_run_shift: Option<Shift>,
    pub left: ArmObservations,
    pub right: ArmObservations,
}
