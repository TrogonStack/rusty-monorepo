#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The socket an SSH agent listens on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSocket(pub(super) PathBuf);

impl AgentSocket {
    pub fn path(&self) -> &Path {
        &self.0
    }
}
