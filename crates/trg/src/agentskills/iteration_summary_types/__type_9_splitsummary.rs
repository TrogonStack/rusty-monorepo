#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SplitSummary {
    pub always_pass: Vec<AssertionStabilityRecord>,
    pub always_fail: Vec<AssertionStabilityRecord>,
    pub helped_by_skill: Vec<HelpedBySkillRecord>,
    /// Set when this split's `with_skill` assertion pass rate has cleared its headroom
    /// threshold, which matters most on the test split: the keep-or-revert verdict can
    /// never read `improved` there once it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headroom: Option<HeadroomWarning>,
}
