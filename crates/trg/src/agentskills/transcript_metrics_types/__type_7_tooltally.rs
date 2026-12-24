#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How every run in a set used one tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolTally {
    pub tool: String,
    /// Runs that called this tool at least once.
    pub runs: RunCount,
    pub calls: ToolCallCount,
    pub repeated_calls: ToolCallCount,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub largest_result_bytes: Option<ResultBytes>,
}
