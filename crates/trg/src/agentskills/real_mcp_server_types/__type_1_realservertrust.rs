#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether the operator agreed to start a real MCP server as themselves.
///
/// Withheld is the default for the same reason `ScaffoldPermission` defaults to withheld: a
/// real server runs author-supplied code with the operator's own reach, so nothing starts
/// one on the strength of a flag alone unless that flag is this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RealServerTrust {
    #[default]
    Withheld,
    Granted,
}

impl RealServerTrust {
    pub fn granted(allowed: bool) -> Self {
        if allowed {
            Self::Granted
        } else {
            Self::Withheld
        }
    }

    pub fn is_granted(self) -> bool {
        matches!(self, Self::Granted)
    }
}
