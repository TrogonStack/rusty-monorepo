#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What the harness's terminal event said about the whole invocation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarnessSummary {
    pub duration_ms: Option<u64>,
    pub api_duration_ms: Option<u64>,
    pub response_model: Option<String>,
}
