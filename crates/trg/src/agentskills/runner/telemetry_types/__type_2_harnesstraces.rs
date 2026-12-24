#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether the harness exports spans of its own for this invocation, which decides
/// whether `trg` rebuilds them from its stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarnessTraces {
    Exported,
    Silent,
}

impl HarnessTraces {
    pub fn exported(exported: bool) -> Self {
        if exported {
            Self::Exported
        } else {
            Self::Silent
        }
    }
}
