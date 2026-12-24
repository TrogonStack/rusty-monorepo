//! A dollar ceiling on what one pass may spend before it stops starting new runs.
//!
//! Attempts default to three draws per (case, scenario) cell, so an ordinary pass now
//! pays for three model calls where it once paid for one. Nothing before this type ever
//! asked what a pass was allowed to spend, so a pass that got the case count, the
//! scenario count, or the draw count wrong spent the difference before a report existed
//! to catch it.

mod constants;
use constants::MICRO_USD_PER_USD;
pub use constants::{FAILURE_KIND_BUDGET, FAILURE_KIND_TOOL_CALL_CAP, FAILURE_KIND_TURN_CAP};
use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::transcript_metrics::{ToolCallCount, TurnCount};

/// A ceiling on what one pass may spend, in US dollars.
///
/// Bounded to strictly positive amounts. A ceiling of zero or less admits no run at all,
/// which is not a budget, it is a way to spell `--runner` and mean nothing to happen.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct CostCeiling(f64);

impl CostCeiling {
    pub fn parse(usd: f64) -> Result<Self, String> {
        if !usd.is_finite() {
            return Err(
                "cost ceiling must be a finite dollar amount: a ceiling that cannot be compared against spend cannot admit or refuse a run"
                    .to_string(),
            );
        }
        if usd <= 0.0 {
            return Err(
                "cost ceiling must be a positive dollar amount: a pass allowed to spend nothing has nothing left to admit"
                    .to_string(),
            );
        }
        Ok(Self(usd))
    }

    pub fn usd(self) -> f64 {
        self.0
    }
}

impl fmt::Display for CostCeiling {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for CostCeiling {
    type Err = String;

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "The established command-line parser contract returns a field-specific String validation message instead of a source-bearing error"
        )
    )]
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let usd: f64 = value
            .trim()
            .parse()
            .map_err(|_| format!("'{value}' is not a dollar amount"))?;
        Self::parse(usd)
    }
}

#[path = "budget_types/__type_1_harnesspricing.rs"]
mod __type_1_harnesspricing;
pub use self::__type_1_harnesspricing::HarnessPricing;

#[path = "budget_types/__type_2_runcost.rs"]
mod __type_2_runcost;
pub use self::__type_2_runcost::RunCost;

#[path = "budget_types/__type_3_passspend.rs"]
mod __type_3_passspend;
pub use self::__type_3_passspend::PassSpend;

#[path = "budget_types/__type_4_admission.rs"]
mod __type_4_admission;
pub use self::__type_4_admission::Admission;

#[path = "budget_types/__type_5_costledger.rs"]
mod __type_5_costledger;
pub use self::__type_5_costledger::CostLedger;

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "The established command-line cap parser returns a field-specific String validation message instead of a source-bearing error"
    )
)]
fn parse_cap(value: &str, what: &str) -> Result<NonZeroU32, String> {
    let count: u32 = value
        .trim()
        .parse()
        .map_err(|_| format!("'{value}' is not a whole number of {what}"))?;
    NonZeroU32::new(count).ok_or_else(|| {
        format!("a cap of zero {what} stops every run before it starts, which is not a cap, it is a way to run nothing")
    })
}

#[path = "budget_types/__type_6_maxtoolcalls.rs"]
mod __type_6_maxtoolcalls;
pub use self::__type_6_maxtoolcalls::MaxToolCalls;

#[path = "budget_types/__type_7_maxturns.rs"]
mod __type_7_maxturns;
pub use self::__type_7_maxturns::MaxTurns;

#[path = "budget_types/__type_8_runcaps.rs"]
mod __type_8_runcaps;
pub use self::__type_8_runcaps::RunCaps;

#[path = "budget_types/__type_9_runcap.rs"]
mod __type_9_runcap;
pub use self::__type_9_runcap::RunCap;

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
