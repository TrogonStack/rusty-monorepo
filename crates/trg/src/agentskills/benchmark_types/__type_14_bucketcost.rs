#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What the runs behind one bucket cost, or why nobody can say.
///
/// A plain total said nothing about how much of its bucket it covered, so a bucket of ten
/// runs where one carried a price published that one run's price as the bucket's cost.
/// Saying which of the two a total is what makes it readable at all.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BucketCost {
    /// Every run in this bucket carried a price, so this total is the bucket's cost.
    Whole {
        #[schemars(range(min = 0.0))]
        usd: f64,
    },
    /// Only some of the bucket's runs carried a price. `runs` is how many, so nobody
    /// reads the total as the whole bucket's.
    Partial {
        #[schemars(range(min = 0.0))]
        usd: f64,
        runs: usize,
    },
    /// At least one run here came from a harness that prices nothing, so this bucket has
    /// no total at all rather than a total that quietly leaves those runs out.
    Unpriced { harness: String },
}

impl BucketCost {
    /// The bucket's own cost, which only a total covering every one of its runs is.
    pub fn whole_bucket_usd(&self) -> Option<f64> {
        match self {
            Self::Whole { usd } => Some(*usd),
            Self::Partial { .. } | Self::Unpriced { .. } => None,
        }
    }
}
