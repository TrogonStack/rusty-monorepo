#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a pass spent, or why nobody can say.
///
/// A harness that publishes no price leaves a ledger holding zero, and a zero in a spend
/// field reads as a cheap pass rather than an unanswered question. Only a total someone
/// actually priced is ever written as a number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PassSpend {
    /// The harness priced its runs, and this is what they came to.
    Priced {
        #[schemars(range(min = 0.0))]
        usd: f64,
    },
    /// The harness reports no price for a run, so this pass has no total to report.
    Unpriced { harness: String },
}

impl PassSpend {
    pub fn usd(&self) -> Option<f64> {
        match self {
            Self::Priced { usd } => Some(*usd),
            Self::Unpriced { .. } => None,
        }
    }
}
