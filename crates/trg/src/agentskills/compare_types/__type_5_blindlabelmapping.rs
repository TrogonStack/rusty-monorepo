#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BlindLabelMapping {
    #[serde(rename = "A")]
    pub label_a: ScenarioKind,
    #[serde(rename = "B")]
    pub label_b: ScenarioKind,
}
