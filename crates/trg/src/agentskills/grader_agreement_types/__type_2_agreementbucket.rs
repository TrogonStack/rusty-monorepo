#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Agreement counted over a set of (run, assertion) pairs a grader scored and a human
/// also labelled.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgreementBucket {
    pub agreements: usize,
    pub disagreements: usize,
    /// `agreements / (agreements + disagreements)`. Absent when nothing in this bucket
    /// has both a grader verdict and a human label yet.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub agreement_rate: Option<f64>,
    /// The Wilson 95% interval around `agreement_rate`. Absent for the same reason.
    pub interval: Option<Interval>,
}

impl AgreementBucket {
    pub(super) fn from_counts(agreements: usize, disagreements: usize) -> Self {
        let proportion = Proportion::observed(agreements, disagreements);
        Self {
            agreements,
            disagreements,
            agreement_rate: proportion.map(Proportion::rate),
            interval: proportion.map(Proportion::interval),
        }
    }

    pub(super) fn empty() -> Self {
        Self::from_counts(0, 0)
    }
}
