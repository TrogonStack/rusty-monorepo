#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraderOutcome {
    Passed {
        evidence: String,
    },
    Failed {
        evidence: String,
    },
    /// The property cannot be observed on this runner, so neither pass nor fail
    /// would be an honest answer.
    Unsupported {
        reason: String,
    },
    /// The grader is a judgement call and must be handed to the LLM grader.
    Deferred {
        criterion: String,
        target: TargetDeclaration,
    },
    /// The grader is a judgement call about two outputs rather than one, so the
    /// judge is asked a different question, from a different prompt, about material
    /// this evaluation already read off disk. Kept apart from `Deferred` so that no
    /// caller can hand the judge a comparison with nothing to compare against.
    Comparison {
        criterion: String,
        target: GradeTarget,
        reference: BaselineReference,
    },
    /// The case, not the run, is malformed: a named schema is missing, unreadable, or
    /// not itself a valid JSON Schema document. Distinct from `Unsupported`, which
    /// means the property is unobservable on this particular runner; this means the
    /// assertion could never be checked on any runner until the case is fixed.
    AuthoringError {
        reason: String,
    },
}

impl GraderOutcome {
    pub(super) fn from_bool(passed: bool, evidence: String) -> Self {
        if passed {
            Self::Passed { evidence }
        } else {
            Self::Failed { evidence }
        }
    }
}
