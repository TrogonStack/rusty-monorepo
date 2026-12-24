#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A grader's call and a human's call on the same assertion, disagreeing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Disagreement {
    pub run_id: String,
    pub assertion_id: String,
    pub grader_kind: GraderKind,
    pub grader_passed: bool,
    pub grader_evidence: String,
    pub human_verdict: HumanVerdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_rationale: Option<String>,
    /// How a judge panel split, when the grader that produced this call was a panel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub votes: Option<JudgeVoteTally>,
}
