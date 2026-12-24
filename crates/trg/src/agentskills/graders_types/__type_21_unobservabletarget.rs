#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why a run cannot answer a question about a target at all, as opposed to
/// answering it in the negative.
///
/// A missing target is still a verdict about the agent: it was asked for something
/// and did not produce it. This is the other case, where nothing about the run was
/// ever going to fill the target in, and neither a pass nor a fail would be about
/// the skill under test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnobservableTarget(pub(super) String);

impl UnobservableTarget {
    pub(super) fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }

    pub fn reason(&self) -> &str {
        &self.0
    }
}
