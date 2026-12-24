#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ModelConfigDimension {
    pub id: String,
    pub capture_status: ModelCaptureStatus,
    pub label: String,
    pub parameters: serde_json::Map<String, serde_json::Value>,
    pub parameter_sources: serde_json::Map<String, serde_json::Value>,
    pub extra: serde_json::Map<String, serde_json::Value>,
}
