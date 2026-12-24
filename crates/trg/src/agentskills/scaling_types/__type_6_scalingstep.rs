#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScalingStep {
    pub weaker: ScalingBundleSummary,
    pub stronger: ScalingBundleSummary,
    pub comparison: ScalingComparison,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outliers: Vec<ScalingOutlier>,
}
