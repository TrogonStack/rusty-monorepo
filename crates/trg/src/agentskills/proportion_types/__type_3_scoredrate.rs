#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A rate over cases together with the Wilson interval around it, serializable for a
/// report rather than kept as a [`Proportion`]: a reader of the report has no way to
/// recompute the interval from `rate` alone, so it rides alongside rather than being
/// dropped at the serialization boundary.
///
/// `rate` and `interval` are derived from `successes`/`trials` rather than independent
/// fields, so deserializing goes through [`Proportion::parse`] to keep a decoded value
/// as internally consistent as one built by [`ScoredRate::from_counts`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, JsonSchema)]
pub struct ScoredRate {
    pub successes: usize,
    pub trials: usize,
    /// Absent when `trials` is zero: nothing was measured.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub rate: Option<f64>,
    pub interval: Option<Interval>,
}

impl ScoredRate {
    pub fn from_counts(successes: usize, trials: usize) -> Self {
        let proportion = Proportion::parse(successes, trials).ok();
        Self {
            successes,
            trials,
            rate: proportion.map(Proportion::rate),
            interval: proportion.map(Proportion::interval),
        }
    }
}

impl<'de> Deserialize<'de> for ScoredRate {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Raw {
            successes: usize,
            trials: usize,
        }

        let raw = Raw::deserialize(deserializer)?;
        if raw.successes == 0 && raw.trials == 0 {
            return Ok(Self::default());
        }
        Proportion::parse(raw.successes, raw.trials)
            .map(|_| Self::from_counts(raw.successes, raw.trials))
            .map_err(de::Error::custom)
    }
}
