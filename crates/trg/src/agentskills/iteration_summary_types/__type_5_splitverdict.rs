#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The verdict for one split's `with_skill` delta against the previous iteration, derived
/// from whether `assertion_pass_rate_delta_interval` excludes zero.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SplitVerdict {
    /// The interval sits entirely above zero: this split's `with_skill` arm did better.
    Improved(SplitDelta),
    /// The interval sits entirely below zero: this split's `with_skill` arm did worse.
    Regressed(SplitDelta),
    /// The interval straddles zero: the change has not beaten this split's own noise.
    Indistinguishable(SplitDelta),
    /// Neither iteration scored a `with_skill` run on this split, so there is nothing to
    /// compare. Never treated as `Indistinguishable`: silence about a split is not a
    /// finding about it.
    NoRuns,
}
