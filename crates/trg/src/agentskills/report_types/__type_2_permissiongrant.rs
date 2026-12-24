#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How much a run's harness subprocess may do to its workspace without asking first.
///
/// Every run passes one of these to its harness explicitly. A harness that is left to
/// decide for itself falls back to whatever permission settings happen to be saved on the
/// operator's machine, and a run shaped by the operator's machine is not a measurement of
/// the skill: the same suite can score differently on two machines, and a run under an
/// isolated environment has no saved settings to fall back on at all. There is deliberately
/// no variant meaning "pass no grant and let the harness decide": that gap is the defect
/// this type exists to make unrepresentable.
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
pub enum PermissionGrant {
    /// Let a run write inside its workspace without prompting, and nothing wider.
    ///
    /// The narrowest grant that still lets a run deliver its work unattended.
    #[default]
    #[value(name = "workspace_write")]
    WorkspaceWrite,
    /// Let a run act without prompting anywhere, including outside its workspace.
    ///
    /// Needed only when a case's task cannot be completed under workspace_write.
    #[value(name = "unrestricted")]
    Unrestricted,
}

impl PermissionGrant {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceWrite => "workspace_write",
            Self::Unrestricted => "unrestricted",
        }
    }
}
