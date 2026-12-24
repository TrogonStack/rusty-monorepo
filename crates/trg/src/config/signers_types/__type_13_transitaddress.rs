#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An OpenBao Transit key reached through a declared backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitAddress {
    pub backend: String,
    pub key: TransitKeyName,
    pub mount: TransitMount,
}
