#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How many cases, out of how many drew a graded attempt, had at least one attempt pass
/// and how many had every attempt pass: the two counts [`case_k_outcome`] rolls up across
/// a scenario's cases.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KCaseCounts {
    pub any_pass: usize,
    pub all_pass: usize,
    pub trials: usize,
}
