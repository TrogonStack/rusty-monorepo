#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The spelling of the `attribute` query key: 1Password documents `attr` as
/// an alias, and a reference must render back the way it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpAttributeKey {
    Attribute,
    Attr,
}

impl OpAttributeKey {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Attribute => "attribute",
            Self::Attr => "attr",
        }
    }
}
