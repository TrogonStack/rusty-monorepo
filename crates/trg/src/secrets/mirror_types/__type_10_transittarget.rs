#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An OpenBao Transit key a private SSH key is imported into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransitTarget {
    pub(super) backend: String,
    /// Which OpenBao the backend reaches: its `addr` as `OpenBaoBackend::new`
    /// normalizes it, so two backends naming one server share a value. A
    /// backend whose `addr` cannot be read without the environment it is
    /// declared against falls back to `backend:<name>`, which no address
    /// spells.
    pub(super) endpoint: String,
    pub(super) key: TransitKeyName,
    pub(super) mount: TransitMount,
}
