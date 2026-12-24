#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why `recommendation` cannot be read as ordinary silence on the test split: the split it
/// depends on most had already used up its room before this iteration ran, so no change
/// could have shown as `improved` there regardless of what the change did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum SaturationCap {
    TestSplitSaturated,
}
