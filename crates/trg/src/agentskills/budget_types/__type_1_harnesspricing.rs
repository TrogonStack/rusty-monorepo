#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether the harness running a pass reports what its runs cost.
///
/// Not every harness publishes a price. One that does not still spends real money, so a
/// pass of its runs cannot be totalled and cannot be bounded, and this is what says which
/// of the two kinds a pass is dealing with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HarnessPricing {
    /// Every completed run comes back with what it cost.
    Publishes,
    /// No run ever comes back with a price. Named, so a report can say which harness.
    Silent { harness: String },
}

impl HarnessPricing {
    /// The one place a harness's reported price becomes what a run's record says about
    /// it, so a harness that prices nothing cannot be written down as a harness that
    /// happened to report nothing this time.
    pub fn price(&self, reported_usd: Option<f64>) -> Option<RunCost> {
        match self {
            Self::Publishes => reported_usd.map(|usd| RunCost::Priced { usd }),
            Self::Silent { harness } => Some(RunCost::Unpriced {
                harness: harness.clone(),
            }),
        }
    }
}
