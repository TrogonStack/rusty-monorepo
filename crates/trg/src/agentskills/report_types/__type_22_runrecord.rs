#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RunRecord {
    pub id: String,
    pub eval_case_id: String,
    pub eval_slug: String,
    /// The case's train/test split, read back from the bundle rather than the manifest,
    /// so a downstream command sees the split a run was actually recorded under even if
    /// the suite has since been edited.
    #[serde(default)]
    pub split: EvalSplit,
    pub scenario_id: ScenarioKind,
    pub iteration: u32,
    pub model_config_id: String,
    pub skill_revision_id: String,
    pub attempt: u32,
    pub status: String,
    #[serde(default = "default_runner_invocations")]
    pub runner_invocations: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_kind: Option<String>,
    pub paths: RunPaths,
    pub mirror_path: String,
    /// The model this run actually executed under, once the case's own choice and the
    /// operator's `--runner-model` are combined.
    ///
    /// `dimensions.model_configs` carries one label for the whole report, so without this a
    /// reader of a suite where cases pick their own models cannot tell which run used which,
    /// and would read every run as having used the operator's model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_model: Option<ModelName>,
    /// Where `runner_model` came from, once the case's own choice and the operator's
    /// `--runner-model` are combined. `None` until the run has been resolved against a
    /// runner; `runner_model` being `None` alongside `Some(RunnerDefault)` means the
    /// harness picked its own default, which no runner reports back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_model_source: Option<ModelSource>,
    /// The tool grant this run was actually given, once the operator's ceiling and the
    /// case's own declaration are combined. `None` means unrestricted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_grant: Option<ToolGrant>,
    pub artifacts: Vec<serde_json::Value>,
    pub metrics: RunMetrics,
    pub cache: Option<RunCacheInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_integrity: Option<SkillIntegrityReport>,
    /// Read-only fixture paths whose staged copy did not match its source after the run.
    ///
    /// Kept apart from `skill_integrity` because that field describes the skill directory,
    /// not the fixtures staged alongside it, and because grading needs to fail a case over
    /// this without also having to interpret a report meant as diagnostic-only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_only_fixture_violations: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Every `expect` mismatch the mock server logged against a call this run made, read
    /// back from `mock-calls.jsonl` after the run finished.
    ///
    /// A violation never stops the mock from answering the call, so it cannot fail the run
    /// on its own; grading turns each one into an ordinary failing assertion instead. A run
    /// that declared no mocks, or violated nothing, serializes exactly as it did before
    /// this field existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mock_violations: Vec<crate::agentskills::mocks::MockViolation>,
    /// This run's own pass rate over its scored assertions, `None` until graded
    /// or when grading scored nothing. Distinct from any suite-wide pass rate:
    /// a run with a low score here can be hidden inside a suite average that
    /// still looks healthy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub case_score: Option<f64>,
    /// The span this run executed under, so a later `grade` or `compare` can link to it.
    /// Absent when tracing was off for the pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<SpanReference>,
    /// The span this run was last graded under, so a later `compare` can link to it.
    /// Absent until graded, or when tracing was off for the grading pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade_trace: Option<SpanReference>,
}

impl RunRecord {
    pub fn span_reference(&self) -> Option<&SpanReference> {
        self.trace.as_ref()
    }

    pub fn grade_span_reference(&self) -> Option<&SpanReference> {
        self.grade_trace.as_ref()
    }

    /// How this attempt counts toward its case's pass@k and pass^k, when it counts at all.
    ///
    /// An attempt the harness failed, timed out, or stopped at a cap is a draw that did
    /// not pass, whatever its assertions say: grading still scores a started run, and a
    /// run that wrote a correct answer and then looped past its cap would otherwise read
    /// as a pass here and as a loss in the iteration summary. A completed attempt counts
    /// by its own score. A skipped or not yet graded attempt counts as nothing.
    pub fn k_attempt_outcome(&self) -> Option<bool> {
        match self.status.as_str() {
            "failed" | "timeout" | "budget_exhausted" => Some(false),
            _ => self.case_score.map(|score| score >= 1.0),
        }
    }

    /// The one way a run is recorded as never having reached the harness.
    pub fn not_started(&mut self, reason: RunNotStarted) {
        self.status = RUN_STATUS_SKIPPED.to_string();
        self.failure_kind = Some(reason.kind().as_str().to_string());
        self.warnings.push(reason.warning());
    }

    /// Whether the harness was invoked for this run at all.
    ///
    /// A run that was not has no workspace and no transcript, so grading it would read
    /// the absence as a wrong answer and fail every assertion, turning a decision trg
    /// made into a reported regression.
    pub fn started(&self) -> bool {
        self.failure_kind.as_deref().and_then(NotStartedKind::parse).is_none()
    }
}
