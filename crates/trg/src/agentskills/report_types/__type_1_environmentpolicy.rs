#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How much of the operator's machine a run's harness subprocess is allowed to see.
///
/// A run that inherits the operator's environment is not reproducible: the harness picks
/// up whatever skills, instructions, MCP servers, and settings happen to be installed for
/// that user, and both arms of a comparison are shifted by them.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    clap::ValueEnum,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentPolicy {
    /// Pass the operator's environment through untouched.
    #[value(name = "inherited")]
    Inherited,
    /// Replace the environment with an allowlist, and leave the harness config home alone.
    #[value(name = "scrubbed")]
    Scrubbed,
    /// Scrub, and additionally give the run its own `HOME` and harness config home.
    ///
    /// The strongest guarantee, and the default. It needs the harness to be able to
    /// authenticate without its host config home, which in practice means credentials
    /// reachable from the environment or from the auth files linked in for the run.
    #[default]
    #[value(name = "isolated")]
    Isolated,
}

impl EnvironmentPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inherited => "inherited",
            Self::Scrubbed => "scrubbed",
            Self::Isolated => "isolated",
        }
    }
}
