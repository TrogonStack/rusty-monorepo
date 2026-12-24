#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The low-cardinality `gen_ai.evaluation.score.label` an evaluation is
/// reported under. `pass` and `fail` are scored; the rest say why nothing was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvaluationLabel {
    Pass,
    Fail,
    Unsupported,
    Excluded,
    Ungraded,
}

impl EvaluationLabel {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Unsupported => "unsupported",
            Self::Excluded => "excluded",
            Self::Ungraded => "ungraded",
        }
    }

    pub(super) fn of(result: &AssertionGradeResult) -> Self {
        match result.outcome() {
            AssertionOutcome::Excluded => Self::Excluded,
            AssertionOutcome::Unsupported => Self::Unsupported,
            AssertionOutcome::Ungraded => Self::Ungraded,
            AssertionOutcome::Scored if result.passed => Self::Pass,
            AssertionOutcome::Scored => Self::Fail,
        }
    }
}
