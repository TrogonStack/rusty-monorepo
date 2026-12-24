#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CiViolationKind {
    RunnerFailure,
    FailedAssertion,
    MissingGrading,
    PassRateBelowMinimum,
    NothingScored,
    Ungraded,
    CaseScoreBelowMinimum,
    CaseNothingScored,
    PassRateRegression,
    TokenBudgetExceeded,
    InputTokenBudgetExceeded,
    OutputTokenBudgetExceeded,
    TokenRegression,
    DurationExceeded,
    DurationRegression,
}
