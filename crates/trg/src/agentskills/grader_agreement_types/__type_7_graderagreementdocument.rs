#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GraderAgreementDocument {
    pub overall: AgreementBucket,
    pub by_grader_kind: AgreementByGraderKind,
    pub disagreements: Vec<Disagreement>,
    pub coverage: CoverageSummary,
}
