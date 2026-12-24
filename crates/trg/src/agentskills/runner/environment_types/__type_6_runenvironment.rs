#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The environment one run's harness subprocess is given.
#[derive(Debug, Clone)]
pub struct RunEnvironment {
    pub(super) policy: EnvironmentPolicy,
    pub(super) vars: BTreeMap<String, String>,
    /// Held apart from `vars` because they are the one thing every policy hands over:
    /// under `Inherited` nothing is cleared, so there is no assembled environment to fold
    /// them into, and a case that declared them would otherwise see them only when the
    /// operator happened not to be inheriting.
    pub(super) case_vars: BTreeMap<String, String>,
    pub(super) config_home: Option<RecordedConfigHome>,
    /// Held apart because, unlike `vars`, they reach the harness under `Inherited` too.
    pub(super) telemetry_vars: BTreeMap<String, String>,
    /// The key variables the harness's own profile names. They are credentials whatever
    /// they are called, so `env.json` leaves them out by name rather than by suffix.
    pub(super) declared_credential_vars: Vec<String>,
    pub(super) forwards_traces: bool,
    pub(super) codex_otel: Option<CodexOtelConfig>,
}

impl RunEnvironment {
    pub fn prepare(
        runner: Runner,
        run_dir: &Path,
        policy: EnvironmentPolicy,
        case_env: Option<&CaseEnv>,
        forwarding: TelemetryForwarding,
    ) -> std::io::Result<Self> {
        let host = host_environment();
        let mut environment = Self::prepare_from(runner, run_dir, policy, case_env, &host)?;
        environment.forward_telemetry(runner, forwarding, &host, ContentCapture::from_env());
        Ok(environment)
    }

    pub(crate) fn forward_telemetry(
        &mut self,
        runner: Runner,
        forwarding: TelemetryForwarding,
        host: &BTreeMap<String, String>,
        content: ContentCapture,
    ) {
        self.telemetry_vars = forwarding.harness_vars(runner, self.policy, host, content);
        self.forwards_traces = forwarding.forwards_traces(runner, host);
        self.codex_otel = (matches!(forwarding, TelemetryForwarding::On)
            && runner.telemetry_passthrough() == HarnessPassthrough::CodexConfig)
            .then(|| CodexOtelConfig::render(host, content))
            .flatten();
    }

    /// The `[otel]` table to hand a codex run, when the operator forwarded telemetry
    /// and configured somewhere to send it.
    pub fn codex_otel(&self) -> Option<&CodexOtelConfig> {
        self.codex_otel.as_ref()
    }

    /// Whether a harness configured through its environment was handed somewhere to
    /// export spans of its own, which makes rebuilding them from its stdout a duplicate.
    pub fn harness_exports_traces(&self) -> bool {
        self.forwards_traces
    }

    pub(crate) fn prepare_from(
        runner: Runner,
        run_dir: &Path,
        policy: EnvironmentPolicy,
        case_env: Option<&CaseEnv>,
        host: &BTreeMap<String, String>,
    ) -> std::io::Result<Self> {
        let basis = runner.config_home().basis();
        let case_vars: BTreeMap<String, String> = case_env
            .into_iter()
            .flat_map(CaseEnv::iter)
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        let declared_credential_vars = runner.declared_credential_vars(host);

        if matches!(policy, EnvironmentPolicy::Inherited) {
            let config_home = host_config_home_record(runner, host, basis)?;
            let mut vars = host.clone();
            vars.extend(case_vars.clone());
            return Ok(Self {
                policy,
                vars,
                case_vars,
                config_home,
                telemetry_vars: BTreeMap::new(),
                declared_credential_vars,
                forwards_traces: false,
                codex_otel: None,
            });
        }

        let admitted_credential_vars = runner.admitted_credential_vars(host, policy, &declared_credential_vars);
        let mut vars = allowlisted(runner, host, &admitted_credential_vars);

        let config_home = if matches!(policy, EnvironmentPolicy::Isolated) {
            // Auth entries are linked to this path from inside the run's config home, so a
            // relative one would resolve from there instead of from where trg was started.
            let host_config_home = runner
                .config_home()
                .resolve_on_host(host)
                .map(std::path::absolute)
                .transpose()?;

            // The harness starts in its workspace, not where trg was started, so a relative
            // run directory would hand it a `HOME` and config home that resolve somewhere
            // else entirely, or that a harness refuses outright. The path is also resolved
            // through any symlink on the way to it: a harness that keeps private state may
            // refuse a home it reaches through a link, as trogonai-agent does under macOS's
            // `/tmp`, which is a link to `/private/tmp`.
            let home = run_dir.join(RUN_HOME_DIR_NAME);
            std::fs::create_dir_all(&home)?;
            let home = std::fs::canonicalize(&home)?;
            vars.insert("HOME".to_string(), path_string(&home));

            let run_config_home = home.join(runner.config_home().dir_name());
            std::fs::create_dir_all(&run_config_home)?;
            if let HarnessConfigHome::Redirectable { var, .. } = runner.config_home() {
                vars.insert(var.to_string(), path_string(&run_config_home));
            }

            if let Some(host_config_home) = &host_config_home {
                link_auth_entries(runner, host_config_home, &run_config_home)?;
                if let Some(var) = runner.credential_locator_var() {
                    vars.entry(var.to_string())
                        .or_insert_with(|| path_string(host_config_home));
                }
            }

            Some(RecordedConfigHome::new(run_config_home, ConfigHomeOrigin::Run, basis)?)
        } else {
            host_config_home_record(runner, host, basis)?
        };

        vars.extend(case_vars.clone());

        Ok(Self {
            policy,
            vars,
            case_vars,
            config_home,
            telemetry_vars: BTreeMap::new(),
            declared_credential_vars,
            forwards_traces: false,
            codex_otel: None,
        })
    }

    pub fn policy(&self) -> EnvironmentPolicy {
        self.policy
    }

    /// Where this run's harness found its config home, when the host gave it a `HOME`
    /// to resolve one against.
    pub fn config_home(&self) -> Option<&RecordedConfigHome> {
        self.config_home.as_ref()
    }

    /// The document to write to this run's `env.json`.
    pub fn record(&self) -> RecordedEnvironment {
        RecordedEnvironment {
            vars: self.recorded_vars(),
            config_home: self.config_home.clone(),
        }
    }

    pub fn apply(&self, command: &mut Command) {
        if !matches!(self.policy, EnvironmentPolicy::Inherited) {
            command.env_clear();
            command.envs(&self.vars);
        }
        command.envs(&self.telemetry_vars);
        command.envs(&self.case_vars);
    }

    /// What the run saw, for `env.json`, with secret-looking values left out.
    pub fn recorded_vars(&self) -> BTreeMap<String, String> {
        self.vars
            .iter()
            .chain(&self.telemetry_vars)
            .filter(|(key, _)| {
                !is_secret_env_key(key) && !is_exporter_header_var(key) && !self.declared_credential_vars.contains(*key)
            })
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}
