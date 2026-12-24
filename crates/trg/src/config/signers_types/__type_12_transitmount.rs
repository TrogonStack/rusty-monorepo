#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A Transit mount, which may be nested (`team/transit`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitMount(pub(super) String);

impl TransitMount {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `None` unless every `/`-separated part is a URL-safe segment.
    pub fn parse(text: &str) -> Option<Self> {
        text.split('/').all(is_segment).then(|| Self(text.to_string()))
    }
}

impl Default for TransitMount {
    /// The mount Transit is enabled at unless told otherwise.
    fn default() -> Self {
        Self(DEFAULT_TRANSIT_MOUNT.to_string())
    }
}
