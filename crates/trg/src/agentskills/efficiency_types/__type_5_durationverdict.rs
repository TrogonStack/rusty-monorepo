#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DurationVerdict {
    Faster(ShiftComparison),
    Slower(ShiftComparison),
    WithinTolerance(ShiftComparison),
    Increased(ShiftComparison),
    Indistinguishable(ShiftComparison),
    Unmeasured { reason: UnmeasuredReason },
    NoRuns,
}

impl From<Judgement> for DurationVerdict {
    fn from(judgement: Judgement) -> Self {
        match judgement {
            Judgement::Lower(comparison) => Self::Faster(comparison),
            Judgement::Higher(comparison) => Self::Slower(comparison),
            Judgement::HigherWithinTolerance(comparison) => Self::WithinTolerance(comparison),
            Judgement::HigherPossiblyBeyondTolerance(comparison) => Self::Increased(comparison),
            Judgement::Straddling(comparison) => Self::Indistinguishable(comparison),
            Judgement::Unmeasured(reason) => Self::Unmeasured { reason },
            Judgement::NoRuns => Self::NoRuns,
        }
    }
}
