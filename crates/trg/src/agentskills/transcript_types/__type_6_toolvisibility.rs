#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether a harness exposes its tool calls in a form we can parse today.
///
/// `Unavailable` is deliberately distinct from "no tools were used": a grader that
/// depends on tool observation must report itself unsupported rather than silently
/// pass or fail when the harness cannot be observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolVisibility {
    Observed,
    Unavailable,
}

impl ToolVisibility {
    pub fn is_observed(self) -> bool {
        matches!(self, Self::Observed)
    }
}
