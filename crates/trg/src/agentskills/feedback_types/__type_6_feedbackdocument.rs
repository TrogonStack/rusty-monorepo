#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FeedbackDocument {
    pub reviewer: String,
    pub reviewed_at: String,
    pub notes: Vec<FeedbackNote>,
    /// Keyed by the stable assertion id a grader's result carries in `grading.json`.
    /// A grader is only trustworthy where a human has actually looked, so this stays
    /// empty rather than inferred until a reviewer records a verdict.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assertion_verdicts: BTreeMap<String, AssertionVerdict>,
}
