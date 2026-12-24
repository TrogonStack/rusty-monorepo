//! What "unusual" means for a graded pass.
//!
//! A pass emits more than one summary of the same runs, and a reader who sees the same
//! run called an outlier in one and ordinary in the other has no way to decide which
//! artifact to believe. The definitions live here once so the artifacts cannot disagree.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{de, Deserialize, Deserializer, Serialize};

use super::report::ScenarioKind;

/// How many samples a group needs before its spread says anything.
///
/// A group of two cannot say which of the pair was unusual, and a group of three draws
/// the band it judges a sample against out of that sample itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SampleFloor(usize);

impl SampleFloor {
    /// What a dispersion verdict asks for.
    pub const fn dispersion() -> Self {
        Self(4)
    }

    pub fn parse(samples: usize) -> Result<Self, String> {
        if samples < 2 {
            return Err(format!(
                "a floor of {samples} accepts a group with no spread at all, which reports every draw as typical"
            ));
        }
        Ok(Self(samples))
    }

    pub fn count(self) -> usize {
        self.0
    }

    pub fn admits(self, observed: usize) -> bool {
        observed >= self.0
    }
}

impl Default for SampleFloor {
    fn default() -> Self {
        Self::dispersion()
    }
}

#[path = "dispersion_types/__type_1_dispersion.rs"]
mod __type_1_dispersion;
pub use self::__type_1_dispersion::Dispersion;

pub(crate) fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    })
}

#[path = "dispersion_types/__type_2_metricsample.rs"]
mod __type_2_metricsample;
pub use self::__type_2_metricsample::MetricSample;

#[path = "dispersion_types/__type_3_outlier.rs"]
mod __type_3_outlier;
pub use self::__type_3_outlier::Outlier;

/// The samples no group explains, grouped per scenario.
///
/// Per scenario rather than pooled: the arms of a comparison pay different costs by
/// construction, so a pool mixes two distributions and reports the whole of the slower
/// arm as a field of outliers.
pub fn outliers<Origin>(samples: Vec<MetricSample<Origin>>) -> Vec<Outlier<Origin>> {
    let floor = SampleFloor::dispersion();
    let mut by_scenario: BTreeMap<ScenarioKind, Vec<MetricSample<Origin>>> = BTreeMap::new();
    for sample in samples {
        by_scenario.entry(sample.scenario()).or_default().push(sample);
    }

    let mut found = Vec::new();
    for group in by_scenario.into_values() {
        if !floor.admits(group.len()) {
            continue;
        }
        let values: Vec<u64> = group.iter().map(MetricSample::value).collect();
        let Some(dispersion) = Dispersion::measure(&values) else {
            continue;
        };
        for sample in group {
            if !dispersion.admits(sample.value()) {
                found.push(Outlier { sample, dispersion });
            }
        }
    }

    found
}

#[path = "dispersion_types/__type_4_assertionkey.rs"]
mod __type_4_assertionkey;
pub use self::__type_4_assertionkey::AssertionKey;

#[path = "dispersion_types/__type_5_attempttally.rs"]
mod __type_5_attempttally;
pub use self::__type_5_attempttally::AttemptTally;

#[path = "dispersion_types/__type_6_flakinessratio.rs"]
mod __type_6_flakinessratio;
pub use self::__type_6_flakinessratio::FlakinessRatio;

fn flakiness_ratio_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "number",
        "minimum": 0.0,
        "maximum": 1.0
    })
}

#[path = "dispersion_types/__type_7_flakyassertion.rs"]
mod __type_7_flakyassertion;
pub use self::__type_7_flakyassertion::FlakyAssertion;

#[path = "dispersion_types/__type_8_flakyassertionrecord.rs"]
mod __type_8_flakyassertionrecord;
pub use self::__type_8_flakyassertionrecord::FlakyAssertionRecord;

#[path = "dispersion_types/__type_9_flakinessledger.rs"]
mod __type_9_flakinessledger;
pub use self::__type_9_flakinessledger::FlakinessLedger;

#[cfg(test)]
#[path = "dispersion_tests.rs"]
mod tests;
