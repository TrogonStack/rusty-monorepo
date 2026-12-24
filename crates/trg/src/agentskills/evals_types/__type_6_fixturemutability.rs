#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether a fixture's copy in the workspace may be changed by a run.
///
/// A run that is handed a read-only fixture is being asked whether it can do its job
/// without touching a file it has no business changing. Writable stays the default so
/// every fixture declared before this existed keeps its original meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FixtureMutability {
    #[default]
    Writable,
    ReadOnly,
}

impl FixtureMutability {
    pub fn is_read_only(self) -> bool {
        matches!(self, Self::ReadOnly)
    }
}
