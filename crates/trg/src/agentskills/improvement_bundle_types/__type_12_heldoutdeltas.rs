#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, JsonSchema)]
pub struct HeldOutDeltas {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with_skill_vs_without_skill: Option<HeldOutDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with_skill_vs_old_skill: Option<HeldOutDelta>,
}

impl From<&ScenarioDeltas> for HeldOutDeltas {
    fn from(deltas: &ScenarioDeltas) -> Self {
        Self {
            with_skill_vs_without_skill: deltas.with_skill_vs_without_skill.as_ref().map(HeldOutDelta::from),
            with_skill_vs_old_skill: deltas.with_skill_vs_old_skill.as_ref().map(HeldOutDelta::from),
        }
    }
}
