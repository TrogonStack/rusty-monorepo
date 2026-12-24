#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A case the stronger configuration scored lower on than the weaker one, despite the
/// operator naming it as the stronger side. Not itself a verdict on the pair: with few
/// draws a single case can move on noise the same way an overall rate can, but the article
/// treats a case that moves backward as worth an author's look regardless.
#[derive(Debug, Clone, Serialize, PartialEq, JsonSchema)]
pub struct ScalingOutlier {
    pub eval_case_id: String,
    pub weaker_pass_rate: f64,
    pub stronger_pass_rate: f64,
}
