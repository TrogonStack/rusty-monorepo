#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a signature for this key must be {expected} bytes, got {got}")]
pub struct SignatureLengthError {
    pub(super) expected: usize,
    pub(super) got: usize,
}
