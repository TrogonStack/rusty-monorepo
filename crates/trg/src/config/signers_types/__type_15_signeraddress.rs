#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where one signature can come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignerAddress {
    Transit(TransitAddress),
    SshAgent(AgentSocket),
}

impl SignerAddress {
    /// How a person reads this address in a warning or an error.
    pub fn describe(&self) -> String {
        match self {
            Self::Transit(t) => format!(
                "Transit key `{}` (mount `{}`) on backend `{}`",
                t.key.as_str(),
                t.mount.as_str(),
                t.backend
            ),
            Self::SshAgent(socket) => format!("SSH agent at `{}`", socket.path().display()),
        }
    }

    /// The low-cardinality name of this address, for telemetry: the backend
    /// that serves a Transit key, or `ssh_agent`.
    pub fn label(&self) -> &str {
        match self {
            Self::Transit(t) => &t.backend,
            Self::SshAgent(_) => "ssh_agent",
        }
    }
}
