#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FeedbackLabelReport {
    pub run_id: String,
    pub assertion_id: String,
    pub verdict: HumanVerdict,
    /// Whether this call replaced a verdict a prior `label` call had already recorded.
    pub replaced: bool,
}
