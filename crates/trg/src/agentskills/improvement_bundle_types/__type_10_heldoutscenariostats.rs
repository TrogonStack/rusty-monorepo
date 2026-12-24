#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct HeldOutScenarioStats {
    pub run_count: usize,
    pub assertions: HeldOutPassFailSummary,
    pub runs: HeldOutPassFailSummary,
}

impl From<&ScenarioBenchmark> for HeldOutScenarioStats {
    fn from(bench: &ScenarioBenchmark) -> Self {
        Self {
            run_count: bench.completed.run_count,
            assertions: HeldOutPassFailSummary::from(&bench.completed.assertions),
            runs: HeldOutPassFailSummary::from(&bench.completed.runs),
        }
    }
}
