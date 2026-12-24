#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Render a server name for the recovery command so it survives a copy-paste into
/// a shell. Config keys are arbitrary strings, so a name can carry spaces or shell
/// metacharacters that would otherwise split it into several arguments.
pub struct FlowConfig {
    /// Default 5 minutes. Override for tests.
    pub callback_timeout: std::time::Duration,
}

impl Default for FlowConfig {
    fn default() -> Self {
        Self {
            callback_timeout: Duration::from_secs(300),
        }
    }
}
