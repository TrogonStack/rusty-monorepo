#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A Transit target as the file spelled it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawTransitTarget {
    pub backend: String,
    pub transit_key: String,
    pub transit_mount: Option<String>,
}
