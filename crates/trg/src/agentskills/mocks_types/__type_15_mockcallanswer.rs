#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether the mock could answer the call at all. Kept beside the violations rather than in
/// an `Err` so that a call which both breaks an `expect` constraint and names a field it was
/// never given still reports the violation it earned.
#[derive(Debug, Clone, PartialEq)]
pub enum MockCallAnswer {
    Answered { text: String, is_error: bool },
    Unresolved(UnresolvedInputPlaceholderError),
}
