#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CoverageSummary {
    /// Scored assertions across every run, regardless of whether a human labelled them.
    pub graded_assertions: usize,
    /// The subset of `graded_assertions` a human has recorded a verdict for.
    pub labeled_assertions: usize,
    pub unlabeled: Vec<UnlabeledAssertion>,
}
