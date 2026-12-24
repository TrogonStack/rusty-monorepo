#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct FailedAssertionGroup {
    pub eval_case_id: String,
    pub eval_slug: String,
    pub failures: Vec<FailedAssertionEntry>,
}
