#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The share of a key's attempts that did not pass, in `0.0..=1.0`.
///
/// A share rather than a count, because one flip out of twelve and six out of twelve are
/// the same verdict and very different findings.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, JsonSchema)]
#[schemars(schema_with = "flakiness_ratio_schema")]
pub struct FlakinessRatio(pub(super) f64);

impl FlakinessRatio {
    pub fn parse(ratio: f64) -> Result<Self, String> {
        if !ratio.is_finite() || !(0.0..=1.0).contains(&ratio) {
            return Err(format!("{ratio} is not a share of the attempts observed"));
        }
        Ok(Self(ratio))
    }

    pub fn value(self) -> f64 {
        self.0
    }

    pub fn percent(self) -> f64 {
        self.0 * 100.0
    }
}

impl<'de> Deserialize<'de> for FlakinessRatio {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let ratio = f64::deserialize(deserializer)?;
        Self::parse(ratio).map_err(de::Error::custom)
    }
}
