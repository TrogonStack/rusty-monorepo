#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The tolerance each metric was judged against, published so a verdict can be read
/// without knowing which flags produced it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct EfficiencyTolerances {
    pub cost: IncreaseTolerance,
    pub duration: IncreaseTolerance,
    pub tokens: IncreaseTolerance,
}
