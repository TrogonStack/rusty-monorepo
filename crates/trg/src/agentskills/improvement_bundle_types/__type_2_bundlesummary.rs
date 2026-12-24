#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct BundleSummary {
    pub iteration: u32,
    pub report_id: String,
    pub skill_name: String,
    pub skill_hash: String,
    pub evals_hash: String,
    pub total_runs: usize,
    pub passed_assertions: usize,
    pub failed_assertions: usize,
    pub completed_runs: usize,
    pub failed_runs: usize,
    pub skipped_runs: usize,
}
