#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The `with_skill` assertion and run pass-rate change between this iteration and the
/// previous one, and the 95% intervals around each. The assertion pass rate drives the
/// verdict this rides alongside: it pools every scored assertion rather than collapsing a
/// case with three assertions and one with one assertion to the same single vote a run
/// pass rate would give them, so it moves on the same evidence the reviewer's bundle does.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct SplitDelta {
    pub assertion_pass_rate_delta: f64,
    pub assertion_pass_rate_delta_interval: Interval,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_pass_rate_delta: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_pass_rate_delta_interval: Option<Interval>,
    /// Change in the fraction of cases where at least one attempt passed ("pass@k"),
    /// `None` when a split drew no graded case in one or both iterations. Distinct from
    /// `run_pass_rate_delta`: that pools attempts, this pools cases, so the two read
    /// differently once a case draws more than one attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_at_k_delta: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_at_k_delta_interval: Option<Interval>,
    /// Change in the fraction of cases where every attempt passed ("pass^k"), the matched
    /// aggregate `pass_at_k_delta` is often mistaken for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_pow_k_delta: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_pow_k_delta_interval: Option<Interval>,
}
