#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Per-eval-case mapping from scenario (and optional attempt) to a `runs/run-NNN` path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvalAliasEntry {
    #[serde(flatten)]
    pub scenarios: HashMap<String, ScenarioAlias>,
}
