#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ScenarioSummary {
    pub scenario_id: ScenarioKind,
    pub total_runs: usize,
    pub passed_runs: usize,
    pub skipped_runs: usize,
    pub failed_runs: usize,
    /// Fraction of this scenario's cases where at least one attempt passed every scored
    /// assertion ("pass@k", best-of-N), pooled with a Wilson interval across the cases
    /// this scenario graded. Easy to mistake for `pass_pow_k`: the two agree only when a
    /// case was drawn once.
    #[serde(default)]
    pub pass_at_k: ScoredRate,
    /// Fraction of this scenario's cases where every attempt passed ("pass^k"), the
    /// matched aggregate `pass_at_k` is often mistaken for.
    #[serde(default)]
    pub pass_pow_k: ScoredRate,
}
