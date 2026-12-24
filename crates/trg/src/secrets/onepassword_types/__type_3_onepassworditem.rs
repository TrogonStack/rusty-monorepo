#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The item one `op item get` reads, and therefore the unit reads are
/// grouped by.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OnePasswordItem {
    pub(super) vault: OpSegment,
    pub(super) title: OpSegment,
}

impl OnePasswordItem {
    pub fn new(vault: OpSegment, title: OpSegment) -> Self {
        Self { vault, title }
    }

    pub fn vault(&self) -> &OpSegment {
        &self.vault
    }

    pub fn title(&self) -> &OpSegment {
        &self.title
    }
}

impl fmt::Display for OnePasswordItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.vault, self.title)
    }
}

impl fmt::Debug for OnePasswordItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OnePasswordItem({}/{})", self.vault, self.title)
    }
}
