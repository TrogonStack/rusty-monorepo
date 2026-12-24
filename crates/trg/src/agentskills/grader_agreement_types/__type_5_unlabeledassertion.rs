#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A scored assertion nobody has labelled yet, named so an author knows exactly which
/// `eval feedback label` call would close the gap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnlabeledAssertion {
    pub run_id: String,
    pub assertion_id: String,
    pub grader_kind: GraderKind,
}
