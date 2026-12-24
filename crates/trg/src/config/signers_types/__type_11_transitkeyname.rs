#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A Transit key name, which becomes a URL path segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitKeyName(pub(super) String);

impl TransitKeyName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `None` unless the text is a single URL-safe segment.
    pub fn parse(text: &str) -> Option<Self> {
        is_segment(text).then(|| Self(text.to_string()))
    }
}
