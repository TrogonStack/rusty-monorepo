#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One grader kind's agreement bucket, for every kind that can appear in a `case.graders`
/// entry. `needs_llm` and `none` are deliberately excluded: the former never survives
/// grading and the latter marks run-integrity results (mock and read-only-fixture
/// violations) that carry no stable assertion id to label in the first place.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgreementByGraderKind {
    pub mechanical: AgreementBucket,
    pub declarative: AgreementBucket,
    pub script: AgreementBucket,
    pub llm: AgreementBucket,
}

impl AgreementByGraderKind {
    pub(super) fn empty() -> Self {
        Self {
            mechanical: AgreementBucket::empty(),
            declarative: AgreementBucket::empty(),
            script: AgreementBucket::empty(),
            llm: AgreementBucket::empty(),
        }
    }

    pub(super) fn bucket_mut(&mut self, kind: GraderKind) -> Option<&mut AgreementBucket> {
        match kind {
            GraderKind::Mechanical => Some(&mut self.mechanical),
            GraderKind::Declarative => Some(&mut self.declarative),
            GraderKind::Script => Some(&mut self.script),
            GraderKind::Llm => Some(&mut self.llm),
            GraderKind::NeedsLlm | GraderKind::None => None,
        }
    }
}

impl AgreementByGraderKind {
    pub(super) fn finalized(self) -> Self {
        Self {
            mechanical: finalize_bucket(self.mechanical),
            declarative: finalize_bucket(self.declarative),
            script: finalize_bucket(self.script),
            llm: finalize_bucket(self.llm),
        }
    }
}
