#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A sample its own group does not account for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outlier<Origin> {
    pub(super) sample: MetricSample<Origin>,
    pub(super) dispersion: Dispersion,
}

impl<Origin> Outlier<Origin> {
    pub fn sample(&self) -> &MetricSample<Origin> {
        &self.sample
    }

    pub fn dispersion(&self) -> Dispersion {
        self.dispersion
    }

    pub fn into_parts(self) -> (MetricSample<Origin>, Dispersion) {
        (self.sample, self.dispersion)
    }
}
