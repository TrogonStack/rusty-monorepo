#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `tools/call` as the mock server logged it: what it was asked, and what it found
/// wrong with the call, if anything.
///
/// Written for every call, not only violating ones, because `mock-calls.jsonl` existing is
/// itself part of the contract (a later feature grades against it); an empty `violations`
/// list is the common case, not something worth pruning from the log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MockCallLogEntry {
    pub server: ServerName,
    pub tool: ToolName,
    pub input: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub violations: Vec<MockViolation>,
    /// When the mock server received the call. Absent on logs written before this field
    /// existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_at: Option<MockCallTimestamp>,
}
