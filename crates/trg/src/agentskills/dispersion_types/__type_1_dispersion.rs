#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where a group of samples sits and how far from that a sample may sit.
///
/// The centre is the median and the spread is the median absolute deviation, not the
/// mean and the standard deviation. Both of the latter are moved by the very sample
/// being looked for: one extreme draw widens the band meant to catch it until the draw
/// falls inside, so an outlier large enough hides itself.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Dispersion {
    pub(super) centre: f64,
    pub(super) spread: f64,
}

impl Dispersion {
    /// How many spreads from the centre a sample is still explained by its group.
    pub const ADMITTED_SPREADS: f64 = 3.0;

    /// Refuses a spread of zero, which happens when more than half of a group holds the
    /// same value. Every value that is not the modal one then sits infinitely far out,
    /// so the whole tail would be published as unusual when nothing about it is.
    pub fn parse(centre: f64, spread: f64) -> Result<Self, String> {
        if !centre.is_finite() || !spread.is_finite() {
            return Err("a dispersion needs a finite centre and spread".to_string());
        }
        if spread <= 0.0 {
            return Err(format!(
                "spread {spread} leaves no room around the centre, so every value that is not exactly {centre} reads as unusual"
            ));
        }
        Ok(Self { centre, spread })
    }

    /// The dispersion of a group, or nothing when the group cannot describe itself.
    pub fn measure(values: &[u64]) -> Option<Self> {
        let mut readings: Vec<f64> = values.iter().map(|value| *value as f64).collect();
        let centre = median(&mut readings)?;
        let mut deviations: Vec<f64> = readings.iter().map(|value| (value - centre).abs()).collect();
        let spread = median(&mut deviations)?;
        Self::parse(centre, spread).ok()
    }

    pub fn centre(self) -> f64 {
        self.centre
    }

    pub fn spread(self) -> f64 {
        self.spread
    }

    pub fn cutoff(self) -> f64 {
        self.centre + Self::ADMITTED_SPREADS * self.spread
    }

    pub fn admits(self, value: u64) -> bool {
        value as f64 <= self.cutoff()
    }
}
