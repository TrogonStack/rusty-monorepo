#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A value written into a backend that stores values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueTarget {
    pub(super) var: SecretVar,
    pub(super) path: SecretPath,
    pub(super) key: SecretKey,
}
