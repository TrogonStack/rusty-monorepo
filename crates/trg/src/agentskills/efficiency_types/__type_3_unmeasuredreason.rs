#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why a metric with runs behind it on both sides still has no verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnmeasuredReason {
    /// One side reported this metric on fewer runs than the per-run shift needs.
    TooFewReadings,
    /// At least one run on one side carried no price, so its arm has no per-run cost to
    /// compare without reading the unpriced runs as free.
    NotEveryRunPriced,
}
