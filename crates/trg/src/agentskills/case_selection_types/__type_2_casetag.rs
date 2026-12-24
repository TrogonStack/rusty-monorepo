#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A tag a case declares, matched exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseTag(pub(super) String);

impl CaseTag {
    pub fn parse(source: &str) -> Result<Self> {
        let source = source.trim();
        if source.is_empty() {
            return Err(selection_error("tag", "a tag cannot be empty"));
        }
        Ok(Self(source.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(super) fn carried_by(&self, case: &EvalCase) -> bool {
        case.tags
            .as_deref()
            .is_some_and(|tags| tags.iter().any(|tag| tag == &self.0))
    }
}
