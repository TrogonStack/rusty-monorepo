#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A summary of assertion and run pass rates, with none of the case content behind them.
///
/// Mirrors [`PassFailSummary`] rather than reusing it directly, so the held-out section
/// never has to widen to whatever else a `ScenarioBenchmark` publishes (durations, tokens,
/// cost) just to round-trip through JSON.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, JsonSchema)]
pub struct HeldOutPassFailSummary {
    pub passed: usize,
    pub failed: usize,
    pub total: usize,
    pub pass_rate: f64,
}

impl From<&PassFailSummary> for HeldOutPassFailSummary {
    fn from(summary: &PassFailSummary) -> Self {
        Self {
            passed: summary.passed,
            failed: summary.failed,
            total: summary.total,
            pass_rate: summary.pass_rate,
        }
    }
}
