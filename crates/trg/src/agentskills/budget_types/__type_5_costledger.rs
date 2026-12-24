#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What one pass has spent, checked before every run and updated after every one that
/// executes.
///
/// Shared across the lanes `execute_all` spawns, so the running total sits behind an
/// atomic rather than a lock: checking it or adding to it must never block a lane on
/// another lane's write. f64 has no atomic form, so the total is kept in micro-dollars,
/// small enough a unit that a real invoice still round-trips through it without losing a
/// cent.
#[derive(Debug)]
pub struct CostLedger {
    pub(super) ceiling: Option<CostCeiling>,
    pub(super) pricing: HarnessPricing,
    pub(super) spent_micro_usd: AtomicU64,
}

impl CostLedger {
    /// Open a ledger for a pass, refusing a ceiling nothing could ever reach.
    ///
    /// A ceiling over a harness that publishes no price is worse than no ceiling at all:
    /// spend stays at zero however long the pass runs, so the ceiling admits every run
    /// and the operator believes they are bounded while the bill grows.
    pub fn open(ceiling: Option<CostCeiling>, pricing: HarnessPricing) -> Result<Self, String> {
        if let (Some(_), HarnessPricing::Silent { harness }) = (ceiling, &pricing) {
            return Err(format!(
                "--max-cost-usd cannot bound a pass run by '{harness}': it reports no price for a run, so spend would stay at zero, every run would be admitted, and the ceiling would promise a limit it could not hold"
            ));
        }
        Ok(Self {
            ceiling,
            pricing,
            spent_micro_usd: AtomicU64::new(0),
        })
    }

    /// What the pass spent, as a report may state it.
    pub fn spend(&self) -> PassSpend {
        match &self.pricing {
            HarnessPricing::Publishes => PassSpend::Priced { usd: self.spent_usd() },
            HarnessPricing::Silent { harness } => PassSpend::Unpriced {
                harness: harness.clone(),
            },
        }
    }

    pub fn ceiling(&self) -> Option<CostCeiling> {
        self.ceiling
    }

    pub fn spent_usd(&self) -> f64 {
        self.spent_micro_usd.load(Ordering::SeqCst) as f64 / MICRO_USD_PER_USD
    }

    /// Add a run's cost to the running total.
    ///
    /// A run the runner never priced adds nothing: a missing price is not a free run, it
    /// is one nobody can charge for yet. The same holds for a price that came back
    /// negative or non-finite, which answers for a bug in a runner rather than a run
    /// that earned money back.
    pub fn record(&self, cost: Option<&RunCost>) {
        let Some(cost_usd) = cost.and_then(RunCost::usd) else {
            return;
        };
        if !cost_usd.is_finite() || cost_usd <= 0.0 {
            return;
        }
        let micro_usd = (cost_usd * MICRO_USD_PER_USD).round() as u64;
        self.spent_micro_usd.fetch_add(micro_usd, Ordering::SeqCst);
    }

    /// Whether a run may start.
    ///
    /// Checked, not reserved. A lane admitted here still spends whatever the run costs
    /// before the next check can see it, so a pass can overshoot by the runs already in
    /// flight when it stops. That is the price of a check cheap enough to run before
    /// every one of them, rather than one that has to coordinate lanes to answer.
    pub fn admit(&self) -> Admission {
        match self.ceiling {
            None => Admission::Proceed,
            Some(ceiling) => {
                let spent_usd = self.spent_usd();
                if spent_usd >= ceiling.usd() {
                    Admission::Exhausted {
                        spent_usd,
                        ceiling_usd: ceiling.usd(),
                    }
                } else {
                    Admission::Proceed
                }
            }
        }
    }

    /// Whether the pass has, as of now, spent its way past the ceiling.
    pub fn exhausted(&self) -> bool {
        matches!(self.admit(), Admission::Exhausted { .. })
    }

    /// Whether the pass spent strictly more than it was allowed to.
    ///
    /// Distinct from `exhausted`, which is true the moment spend reaches the ceiling.
    /// A pass whose last run lands exactly on the ceiling is exhausted, in that it would
    /// admit nothing further, but it has not overspent: every run it was asked for ran,
    /// and it paid what it said it would. Only this answers "did the operator get less,
    /// or pay more, than the ceiling promised".
    pub fn overspent(&self) -> bool {
        match self.ceiling {
            None => false,
            Some(ceiling) => self.spent_usd() > ceiling.usd(),
        }
    }
}
