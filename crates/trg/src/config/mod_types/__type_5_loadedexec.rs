#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A launch target for `trg exec`, its `env` fully resolved.
#[derive(Debug, Clone)]
pub struct LoadedExec {
    pub command: String,
    pub args: Vec<String>,
    pub unset: Vec<String>,
    pub env: HashMap<String, String>,
}
