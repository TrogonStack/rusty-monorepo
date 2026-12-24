#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(title = "trg skills eval benchmark")]
pub struct BenchmarkDocument {
    pub report_id: String,
    pub generated_at: String,
    pub failed_runs_mode: FailedRunsMode,
    pub scenarios: BTreeMap<String, ScenarioBenchmark>,
    pub deltas: ScenarioDeltas,
    /// The same scenario stats and deltas, narrowed to each split, so a train gain and a
    /// flat test result sit side by side with the overall numbers above rather than
    /// requiring a second run of this command per split.
    pub by_split: BTreeMap<EvalSplit, SplitBenchmark>,
    /// Set when the with_skill arm's assertion pass rate has cleared its headroom
    /// threshold overall, so a change to the skill has no room left to show up in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headroom: Option<HeadroomWarning>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iteration_comparison: Option<IterationComparison>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_eval_scenario: Vec<EvalScenarioAttemptRow>,
    pub iteration_summary: IterationSummary,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<EvalSuiteDriftWarning>,
}
