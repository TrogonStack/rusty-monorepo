#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One metric's per-run shift from the previous iteration's with_skill runs to this
/// one's, and the previous median the tolerance was scaled by.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShiftComparison {
    /// The current run minus the previous run, in the metric's own unit, with its 95%
    /// interval.
    pub shift: Shift,
    pub previous_median: f64,
    /// Runs on each side that reported this metric.
    pub current_runs: usize,
    pub previous_runs: usize,
}
