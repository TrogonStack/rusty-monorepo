#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The document written to a run's `env.json`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RecordedEnvironment {
    pub vars: BTreeMap<String, String>,
    /// Absent only when the host gave a run neither the harness's override variable nor
    /// a `HOME` to resolve a config home against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_home: Option<RecordedConfigHome>,
}
