#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalSuiteDriftReport {
    pub current_hash: String,
    pub previous_hash: String,
    pub added_eval_ids: Vec<String>,
    pub removed_eval_ids: Vec<String>,
}
