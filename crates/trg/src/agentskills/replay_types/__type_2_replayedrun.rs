#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A run rebuilt under a replayed suite, and where its run span landed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReplayedRun {
    pub run_id: String,
    pub span: SpanReference,
}
