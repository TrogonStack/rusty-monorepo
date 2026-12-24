#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One tool call as a transcript recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedToolCall<'a> {
    pub tool: &'a str,
    pub arguments: Option<&'a str>,
    pub result: Option<&'a str>,
}
