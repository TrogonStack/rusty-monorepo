#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IterationSummaryDocument {
    pub report_id: String,
    pub iteration: u32,
    pub generated_at: String,
    pub failed_runs_mode: FailedRunsMode,
    pub always_pass: Vec<AssertionStabilityRecord>,
    pub always_fail: Vec<AssertionStabilityRecord>,
    pub helped_by_skill: Vec<HelpedBySkillRecord>,
    pub flaky_assertions: Vec<FlakyAssertionRecord>,
    pub timing_outliers: Vec<TimingOutlierRecord>,
    pub token_outliers: Vec<TokenOutlierRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cross_iteration: Option<CrossIterationSection>,
    /// The same assertion stability and with-skill-vs-without-skill records, narrowed to
    /// each split, so a train gain and a flat test result sit side by side with the
    /// overall numbers above.
    pub by_split: BTreeMap<EvalSplit, SplitSummary>,
    /// Set when the overall `with_skill` assertion pass rate has cleared its headroom
    /// threshold, so a change to the skill has no room left to show up in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headroom: Option<HeadroomWarning>,
    /// Whether this iteration's `with_skill` arm beat the previous iteration's on each
    /// split, and what that says about keeping or reverting the change. Absent when there
    /// is no previous iteration to compare against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_or_revert: Option<KeepOrRevertSection>,
    /// How each scenario's runs used each tool, from the runs whose transcripts were
    /// measured. Empty for a report recorded before transcripts were measured.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_usage: Vec<ScenarioToolUsage>,
}
