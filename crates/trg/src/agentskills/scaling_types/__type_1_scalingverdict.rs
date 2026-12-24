#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The verdict for one comparison's `with_skill` assertion pass-rate delta, derived from
/// whether the Newcombe interval around `stronger - weaker` excludes zero.
#[derive(Debug, Clone, Serialize, PartialEq, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ScalingVerdict {
    /// The interval sits entirely above zero: the stronger configuration did better.
    Improved(ScalingDelta),
    /// The interval sits entirely below zero: the stronger configuration did worse.
    Regressed(ScalingDelta),
    /// The interval straddles zero: the configurations have not separated on this suite.
    Flat(ScalingDelta),
    /// Neither bundle scored a `with_skill` run here, so there is nothing to compare.
    /// Never read as `Flat`: silence about a split is not a finding that it held steady.
    NoRuns,
}
