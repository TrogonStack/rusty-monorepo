#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a `tools/call` against a fixed mock answers with, before it is wrapped in whatever
/// transport-level shape the caller needs (MCP `CallToolResult` for the mock server, a plain
/// value for a test).
#[derive(Debug, Clone, PartialEq)]
pub struct MockCallOutcome {
    pub violations: Vec<MockViolation>,
    pub answer: MockCallAnswer,
}
