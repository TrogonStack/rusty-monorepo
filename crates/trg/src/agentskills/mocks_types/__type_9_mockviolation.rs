#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MockViolation {
    pub server: ServerName,
    pub tool: ToolName,
    pub path: ExpectPath,
    pub constraint: String,
    pub received: serde_json::Value,
}
