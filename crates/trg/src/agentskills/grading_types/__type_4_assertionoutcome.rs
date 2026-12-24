#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which single bucket a result belongs to.
///
/// The three markers are independent options, so one result can carry several
/// at once and anything counting over them has to decide which wins. Deciding
/// that here, once, is what stops a printed list from naming assertions that
/// the number printed beside it does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssertionOutcome {
    /// Deliberately out of scope for this arm, which settles the result no
    /// matter what else is true of it: a check nobody was going to score loses
    /// nothing by also having been unanswerable.
    Excluded,
    /// The harness cannot answer this kind of question at all.
    Unsupported,
    /// In scope and answerable in principle, but nothing attempted it.
    Ungraded,
    /// Counted for or against the skill.
    Scored,
}
