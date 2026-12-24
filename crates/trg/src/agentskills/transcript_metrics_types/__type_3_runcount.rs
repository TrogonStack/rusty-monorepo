#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How many runs a tally covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct RunCount(pub(super) u64);

impl RunCount {
    pub fn new(runs: u64) -> Self {
        Self(runs)
    }

    pub fn get(self) -> u64 {
        self.0
    }

    pub fn of(runs: usize) -> Self {
        Self(u64::try_from(runs).unwrap_or(u64::MAX))
    }

    pub(super) fn increment(&mut self) {
        self.0 += 1;
    }
}

impl fmt::Display for RunCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
