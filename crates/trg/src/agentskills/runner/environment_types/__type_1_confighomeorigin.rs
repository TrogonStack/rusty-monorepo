#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether a run's config home belonged to the operator or was made for the run.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConfigHomeOrigin {
    /// The run saw the operator's own config home, with its skills, instructions, MCP
    /// servers, and history.
    Host,
    /// The config home was created for this run and holds only what an isolated run
    /// needs to authenticate.
    Run,
}
