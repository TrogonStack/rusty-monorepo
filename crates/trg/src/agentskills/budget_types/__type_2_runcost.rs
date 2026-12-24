#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What one run cost, or why nobody can say.
///
/// A run whose harness prices nothing and a run whose harness prices everything but did
/// not price this one are two different facts, and a bare absent number carries neither.
/// A reader totalling an absent price as zero reports a harness as cheap when what it
/// actually did was decline to answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunCost {
    /// The harness priced this run, and this is what it came to.
    Priced {
        #[schemars(range(min = 0.0))]
        usd: f64,
    },
    /// The harness prices no run at all, so this one has no cost to report and is not a
    /// run that cost nothing. Named, so a report totalling a mixed history can say which
    /// harness it cannot total.
    Unpriced { harness: String },
}

impl RunCost {
    pub fn usd(&self) -> Option<f64> {
        match self {
            Self::Priced { usd } => Some(*usd),
            Self::Unpriced { .. } => None,
        }
    }

    pub fn is_unpriced(&self) -> bool {
        matches!(self, Self::Unpriced { .. })
    }
}
