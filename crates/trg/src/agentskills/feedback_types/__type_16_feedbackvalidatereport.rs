#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct FeedbackValidateReport {
    pub validated: usize,
    pub errors: Vec<String>,
}
