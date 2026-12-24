#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What the two verdicts above say to do with the change under review.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Recommendation {
    /// The held-out split improved: the change generalized past the cases it was tuned on.
    Keep,
    /// The held-out split regressed: the change made the skill worse where it counts.
    Revert,
    /// Train improved while test did not, which is what a skill that learned the suite
    /// instead of the task looks like.
    SuspectedOverfitting,
    /// Neither split moved far enough to say either way, or the suites being compared are
    /// not the same suite.
    Inconclusive,
}
