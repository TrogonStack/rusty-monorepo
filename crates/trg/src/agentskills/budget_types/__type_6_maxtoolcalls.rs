#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The most tool calls one run may make before it is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MaxToolCalls(pub(super) NonZeroU32);

impl MaxToolCalls {
    pub fn get(self) -> u32 {
        self.0.get()
    }
}

impl FromStr for MaxToolCalls {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        parse_cap(value, "tool calls").map(Self)
    }
}

impl fmt::Display for MaxToolCalls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
