#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The most model turns one run may take before it is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MaxTurns(pub(super) NonZeroU32);

impl MaxTurns {
    pub fn get(self) -> u32 {
        self.0.get()
    }
}

impl FromStr for MaxTurns {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        parse_cap(value, "turns").map(Self)
    }
}

impl fmt::Display for MaxTurns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
