#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

pub struct EvalRunRequest<'a> {
    pub eval: &'a EvalCase,
    pub scenario: ScenarioKind,
    pub skill_md: &'a str,
    pub skill_path: &'a Path,
    pub eval_dir: EvalDirName,
    pub old_skill_md: Option<&'a str>,
    pub old_skill_path: Option<&'a Path>,
    pub workspace_dir: &'a Path,
    pub transcript_path: &'a Path,
    pub stderr_path: &'a Path,
    pub runner_model: Option<&'a str>,
    pub timeout_secs: Option<u64>,
    pub skill_staging: SkillStaging,
    pub environment: EnvironmentPolicy,
    pub permission: PermissionGrant,
    pub scaffold_permission: ScaffoldPermission,
    /// The tool grant this run was actually given, once the operator's ceiling and the
    /// case's own declaration are combined. `None` means unrestricted: nobody asked for
    /// a tool allowlist. A runner that does not drive `ToolAllowlist` is never handed a
    /// `Some` here; a case or operator that asks for one against such a runner is
    /// refused earlier, before a runner is ever invoked.
    pub tool_grant: Option<ToolGrant>,
    /// Where the generated mock server table lives, in each format a harness reads, when
    /// the case declares mocks and the runner drives `McpServers`. Runners that do not
    /// drive that control simply ignore it; a case that declares mocks against one of those
    /// runners is refused earlier, before a runner is ever invoked.
    pub mcp_config: Option<MaterializedMcpConfig>,
    /// Whether the harness is handed what it needs to export its own telemetry.
    pub telemetry_forwarding: TelemetryForwarding,
    /// How many tool calls and turns the run may take before it is stopped.
    pub caps: RunCaps,
}

impl EvalRunRequest<'_> {
    /// The run's own directory, which holds its transcript and, when isolated, its `HOME`.
    pub fn run_dir(&self) -> &Path {
        self.transcript_path.parent().unwrap_or(self.workspace_dir)
    }
}
