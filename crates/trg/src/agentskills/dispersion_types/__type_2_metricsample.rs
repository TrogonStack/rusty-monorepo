#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One metric reading together with the run it was taken from.
///
/// The reading on its own cannot be published: an operator told that something took an
/// unusual amount of time has nowhere to go unless the run is named alongside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetricSample<Origin> {
    pub(super) scenario: ScenarioKind,
    pub(super) origin: Origin,
    pub(super) value: u64,
}

impl<Origin> MetricSample<Origin> {
    pub fn new(scenario: ScenarioKind, origin: Origin, value: u64) -> Self {
        Self {
            scenario,
            origin,
            value,
        }
    }

    pub fn scenario(&self) -> ScenarioKind {
        self.scenario
    }

    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    pub fn value(&self) -> u64 {
        self.value
    }

    pub fn into_parts(self) -> (ScenarioKind, Origin, u64) {
        (self.scenario, self.origin, self.value)
    }
}
