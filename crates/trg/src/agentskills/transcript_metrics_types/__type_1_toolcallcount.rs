#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How many tool calls a run, or one tool within it, made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ToolCallCount(pub(super) u64);

impl ToolCallCount {
    pub fn new(calls: u64) -> Self {
        Self(calls)
    }

    pub fn get(self) -> u64 {
        self.0
    }

    pub(super) fn increment(&mut self) {
        self.0 += 1;
    }
}

impl std::ops::Add for ToolCallCount {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl fmt::Display for ToolCallCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
