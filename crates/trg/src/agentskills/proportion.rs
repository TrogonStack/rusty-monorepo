//! How much a pass rate measured from a handful of draws is entitled to claim.
//!
//! A scenario arm is a few draws, not a survey. Subtracting one arm's rate from
//! another's produces a number that reads like a finding, and published on its own it
//! invites a reader to act on a difference the same skill would have produced again by
//! chance. The interval says how wide the answer actually is, so a difference that has
//! not separated the arms looks like one.

mod constants;
pub(crate) use constants::DEVIATE;
use schemars::JsonSchema;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};

/// A rate together with the draws it was measured from.
///
/// The draws are kept rather than divided away because the rate alone cannot say how
/// much it is worth: two thirds out of three and two thousand out of three thousand are
/// the same number and not the same claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Proportion {
    successes: usize,
    trials: usize,
}

impl Proportion {
    pub fn parse(successes: usize, trials: usize) -> Result<Self, String> {
        if trials == 0 {
            return Err("a proportion of nothing has no rate to report".to_string());
        }
        if successes > trials {
            return Err(format!(
                "{successes} successes out of {trials} draws counts a draw twice"
            ));
        }
        Ok(Self { successes, trials })
    }

    /// The proportion behind a passed/failed tally, or nothing when nothing was scored.
    pub fn observed(passed: usize, failed: usize) -> Option<Self> {
        Self::parse(passed, passed + failed).ok()
    }

    pub fn successes(self) -> usize {
        self.successes
    }

    pub fn trials(self) -> usize {
        self.trials
    }

    pub fn rate(self) -> f64 {
        self.successes as f64 / self.trials as f64
    }

    /// The Wilson score interval, which is asymmetric and stays inside `0.0..=1.0`.
    ///
    /// The textbook normal interval is neither: three passes out of three puts it at
    /// `1.0 ± 0.0`, reporting a certainty three draws cannot support, and it runs past
    /// the ends of the scale at rates near either one.
    pub fn interval(self) -> Interval {
        let n = self.trials as f64;
        let p = self.rate();
        let z2 = DEVIATE * DEVIATE;
        let denominator = 1.0 + z2 / n;
        let centre = (p + z2 / (2.0 * n)) / denominator;
        let half_width = DEVIATE / denominator * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
        Interval::parse((centre - half_width).max(0.0), (centre + half_width).min(1.0))
            .expect("a Wilson interval of a parsed proportion is finite and ordered")
    }
}

#[path = "proportion_types/__type_1_interval.rs"]
mod __type_1_interval;
pub use self::__type_1_interval::Interval;

/// The interval around `left - right`, by Newcombe's hybrid score method.
///
/// The difference is built from each arm's own Wilson interval rather than from a pooled
/// normal approximation, so it keeps working at the rates an eval arm actually lands on:
/// all-pass and all-fail arms are ordinary results here, and are exactly where the
/// normal approximation reports a width of zero.
pub fn difference(left: Proportion, right: Proportion) -> Interval {
    let (l, r) = (left.interval(), right.interval());
    let difference = left.rate() - right.rate();
    let below = ((left.rate() - l.low()).powi(2) + (r.high() - right.rate()).powi(2)).sqrt();
    let above = ((l.high() - left.rate()).powi(2) + (right.rate() - r.low()).powi(2)).sqrt();
    Interval::parse(difference - below, difference + above)
        .expect("a difference interval built from two finite intervals is finite and ordered")
}

/// Whether at least one attempt passed, and whether every attempt passed, among one
/// case's own attempts. `None` when the case drew no graded attempt at all, so an
/// ungraded case does not silently count as a loss under either reading.
pub fn case_k_outcome(attempts_passed: impl IntoIterator<Item = bool>) -> Option<(bool, bool)> {
    let mut any = false;
    let mut all = true;
    let mut drew_one = false;
    for passed in attempts_passed {
        drew_one = true;
        any = any || passed;
        all = all && passed;
    }
    drew_one.then_some((any, all))
}

#[path = "proportion_types/__type_2_kcasecounts.rs"]
mod __type_2_kcasecounts;
pub use self::__type_2_kcasecounts::KCaseCounts;

pub fn k_case_counts(outcomes: impl IntoIterator<Item = (bool, bool)>) -> KCaseCounts {
    let mut counts = KCaseCounts::default();
    for (any, all) in outcomes {
        counts.trials += 1;
        counts.any_pass += any as usize;
        counts.all_pass += all as usize;
    }
    counts
}

#[path = "proportion_types/__type_3_scoredrate.rs"]
mod __type_3_scoredrate;
pub use self::__type_3_scoredrate::ScoredRate;

#[cfg(test)]
#[path = "proportion_tests.rs"]
mod tests;
