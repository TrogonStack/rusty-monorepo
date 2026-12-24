#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(title = "trg skills eval scaling")]
pub struct ScalingDocument {
    pub generated_at: String,
    pub suite_evals_hash: String,
    pub bundles: Vec<ScalingBundleSummary>,
    /// Adjacent-pair comparisons, in the weakest-to-strongest order the operator listed
    /// the bundles in.
    pub steps: Vec<ScalingStep>,
    /// The weakest bundle against the strongest, regardless of how many steps sit between
    /// them, so a curve that dips in the middle and recovers by the end is not read as an
    /// end-to-end improvement no single step earned.
    pub end_to_end: ScalingStep,
}
