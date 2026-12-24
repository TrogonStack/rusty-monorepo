#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The only way substituting `{{input....}}` can fail: the mock's text names a field the
/// call did not carry.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{server}/{tool}: `{{{{input.{dotted_path}}}}}` has no matching value in the call input")]
pub struct UnresolvedInputPlaceholderError {
    pub server: ServerName,
    pub tool: ToolName,
    pub dotted_path: String,
}
