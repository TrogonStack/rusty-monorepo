#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How a run used one tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolUsage {
    pub tool: String,
    pub calls: ToolCallCount,
    /// Calls with the same arguments as an earlier call to this tool in the same run.
    pub repeated_calls: ToolCallCount,
    /// Absent when no call to this tool reported a result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub largest_result_bytes: Option<ResultBytes>,
}
