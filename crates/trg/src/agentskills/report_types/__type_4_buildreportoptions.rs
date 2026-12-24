#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone)]
pub struct BuildReportOptions {
    pub report_id: Option<String>,
    pub generated_at: Option<String>,
    pub iteration: Option<u32>,
    /// What the operator asked for, or `None` when they said nothing and each case decides.
    pub attempts: Option<AttemptCount>,
    /// Filesystem path used to read the old skill directory (for hashing).
    pub old_skill_path: Option<PathBuf>,
    /// User-supplied path recorded in report metadata.
    pub user_old_skill_path: Option<PathBuf>,
    /// CLI runner kind when `--runner` is set (e.g. `codex`, `claude-code`).
    pub runner: Option<String>,
    /// Resolved runner binary path from the pre-run availability probe.
    pub runner_binary: Option<String>,
    /// Runner `--version` output captured during the availability probe.
    pub runner_version: Option<String>,
    /// How the skill is staged into each run workspace.
    pub skill_staging: SkillStaging,
    /// How much of the operator's machine each run is allowed to see.
    pub environment: EnvironmentPolicy,
    /// What a run's harness subprocess was asked to do, and what it actually enforced.
    pub permission: PermissionOutcome,
    /// The operator's ceiling on which tools a run's harness may reach for.
    ///
    /// `None` means the operator set no ceiling; a case can still narrow the grant on
    /// its own even when this is `None`.
    pub allowed_tools: Option<ToolGrant>,
    /// Which of the suite's cases this run covers.
    pub cases: CaseSelection,
    /// Directory, relative to the skill root, the suite is resolved from.
    pub eval_dir: EvalDirName,
    /// Whether each run's harness exports its own telemetry.
    pub telemetry_forwarding: TelemetryForwarding,
}

impl Default for BuildReportOptions {
    fn default() -> Self {
        Self {
            report_id: None,
            generated_at: None,
            iteration: None,
            attempts: Some(AttemptCount::single()),
            old_skill_path: None,
            user_old_skill_path: None,
            runner: None,
            runner_binary: None,
            runner_version: None,
            skill_staging: SkillStaging::default(),
            environment: EnvironmentPolicy::default(),
            permission: PermissionOutcome::default(),
            allowed_tools: None,
            cases: CaseSelection::default(),
            eval_dir: EvalDirName::default(),
            telemetry_forwarding: TelemetryForwarding::Off,
        }
    }
}
