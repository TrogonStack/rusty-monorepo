#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, PartialEq, Eq, JsonSchema)]
pub struct EvalSuiteDriftWarning {
    pub kind: String,
    pub current_hash: String,
    pub previous_hash: String,
    pub added_eval_ids: Vec<String>,
    pub removed_eval_ids: Vec<String>,
}

impl From<&EvalSuiteDriftReport> for EvalSuiteDriftWarning {
    fn from(drift: &EvalSuiteDriftReport) -> Self {
        Self {
            kind: WARNING_KIND.to_string(),
            current_hash: drift.current_hash.clone(),
            previous_hash: drift.previous_hash.clone(),
            added_eval_ids: drift.added_eval_ids.clone(),
            removed_eval_ids: drift.removed_eval_ids.clone(),
        }
    }
}
