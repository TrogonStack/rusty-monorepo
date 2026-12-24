#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Each verdict below reads the same way: the regressing status means the whole interval
/// sits above the tolerance, `within_tolerance` means it sits above zero and wholly inside
/// the tolerance, `increased` means it sits above zero but reaches past the tolerance, so
/// the runs cannot say which side of it the increase falls, the improving status means it
/// sits entirely below zero, and `indistinguishable` means it reaches zero.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CostVerdict {
    Cheaper(ShiftComparison),
    Costlier(ShiftComparison),
    WithinTolerance(ShiftComparison),
    Increased(ShiftComparison),
    Indistinguishable(ShiftComparison),
    Unmeasured { reason: UnmeasuredReason },
    NoRuns,
}

impl From<Judgement> for CostVerdict {
    fn from(judgement: Judgement) -> Self {
        match judgement {
            Judgement::Lower(comparison) => Self::Cheaper(comparison),
            Judgement::Higher(comparison) => Self::Costlier(comparison),
            Judgement::HigherWithinTolerance(comparison) => Self::WithinTolerance(comparison),
            Judgement::HigherPossiblyBeyondTolerance(comparison) => Self::Increased(comparison),
            Judgement::Straddling(comparison) => Self::Indistinguishable(comparison),
            Judgement::Unmeasured(reason) => Self::Unmeasured { reason },
            Judgement::NoRuns => Self::NoRuns,
        }
    }
}
