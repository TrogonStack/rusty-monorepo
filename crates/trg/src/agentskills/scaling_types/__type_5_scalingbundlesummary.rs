#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The model config captured for one bundle in the comparison, so a reader of a step can
/// tell which configuration is named `weaker` and `stronger` without opening its report.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScalingBundleSummary {
    pub report_dir: String,
    pub report_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_config: Option<ModelConfigDimension>,
}
