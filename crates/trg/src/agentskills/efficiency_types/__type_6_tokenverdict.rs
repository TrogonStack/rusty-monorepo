#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TokenVerdict {
    FewerTokens(ShiftComparison),
    MoreTokens(ShiftComparison),
    WithinTolerance(ShiftComparison),
    Increased(ShiftComparison),
    Indistinguishable(ShiftComparison),
    Unmeasured { reason: UnmeasuredReason },
    NoRuns,
}

impl From<Judgement> for TokenVerdict {
    fn from(judgement: Judgement) -> Self {
        match judgement {
            Judgement::Lower(comparison) => Self::FewerTokens(comparison),
            Judgement::Higher(comparison) => Self::MoreTokens(comparison),
            Judgement::HigherWithinTolerance(comparison) => Self::WithinTolerance(comparison),
            Judgement::HigherPossiblyBeyondTolerance(comparison) => Self::Increased(comparison),
            Judgement::Straddling(comparison) => Self::Indistinguishable(comparison),
            Judgement::Unmeasured(reason) => Self::Unmeasured { reason },
            Judgement::NoRuns => Self::NoRuns,
        }
    }
}
