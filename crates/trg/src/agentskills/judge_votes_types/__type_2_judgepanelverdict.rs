#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a panel decided, and the opinion that speaks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgePanelVerdict<T> {
    pub opinion: T,
    pub tally: JudgeVoteTally,
}
