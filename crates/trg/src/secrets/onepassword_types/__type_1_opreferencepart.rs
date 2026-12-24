#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which segment of an `op://` reference [`OpReferenceError::Dash`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpReferencePart {
    Vault,
    Item,
}

impl fmt::Display for OpReferencePart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Vault => "vault",
            Self::Item => "item",
        })
    }
}
