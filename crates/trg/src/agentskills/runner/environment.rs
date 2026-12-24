//! The process environment a single eval run is executed in.
//!
//! A run inherits nothing by accident. Everything the harness subprocess can see is
//! either on an explicit allowlist or was put there for this run.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::forwarding::{is_exporter_header_var, CodexOtelConfig, HarnessPassthrough, TelemetryForwarding};
use super::Runner;
use crate::agentskills::case_env::CaseEnv;
use crate::agentskills::redact::is_secret_env_key;
use crate::agentskills::report::EnvironmentPolicy;
use crate::telemetry::ContentCapture;

mod constants;

pub use constants::RUN_HOME_DIR_NAME;
use constants::{
    CLOUD_CREDENTIAL_PREFIXES, NETWORK_VARS, OPENCODE_CONFIG_FILE, OPENCODE_SIGN_IN_MEMBERS, PI_MODELS_FILE,
    PROCESS_VARS, TROGONAI_AGENT_SETTINGS_FILE,
};

/// Where a harness keeps the per-user state that changes what its agent does: installed
/// skills, global instruction files, MCP servers, permission settings, and history.
///
/// This is the state that makes an eval unreproducible on someone else's machine, so
/// [`EnvironmentPolicy::Isolated`] moves it aside for the duration of a run.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum HarnessConfigHome {
    /// The harness honours a variable, so a run's config home can be named directly.
    Redirectable { var: &'static str, dir_name: &'static str },
    /// The harness has no override, so a run's config home only moves when `HOME` does.
    HomeRelative { dir_name: &'static str },
}

impl HarnessConfigHome {
    fn dir_name(self) -> &'static str {
        match self {
            Self::Redirectable { dir_name, .. } | Self::HomeRelative { dir_name } => dir_name,
        }
    }

    fn resolve_on_host(self, host: &BTreeMap<String, String>) -> Option<PathBuf> {
        if let Self::Redirectable { var, .. } = self {
            if let Some(configured) = host.get(var) {
                return Some(PathBuf::from(configured));
            }
        }
        host.get("HOME").map(|home| Path::new(home).join(self.dir_name()))
    }

    /// How this config home is found, independent of where it currently points.
    fn basis(self) -> ConfigHomeBasis {
        match self {
            Self::Redirectable { var, .. } => ConfigHomeBasis::Variable { name: var.to_string() },
            Self::HomeRelative { .. } => ConfigHomeBasis::HomeRelative,
        }
    }
}

#[path = "environment_types/__type_1_confighomeorigin.rs"]
mod __type_1_confighomeorigin;
pub use self::__type_1_confighomeorigin::ConfigHomeOrigin;

#[path = "environment_types/__type_2_confighomebasis.rs"]
mod __type_2_confighomebasis;
pub use self::__type_2_confighomebasis::ConfigHomeBasis;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
struct DeclaredConfigHome {
    path: String,
    origin: ConfigHomeOrigin,
    basis: ConfigHomeBasis,
}

#[path = "environment_types/__type_3_recordedconfighome.rs"]
mod __type_3_recordedconfighome;
pub use self::__type_3_recordedconfighome::RecordedConfigHome;

#[path = "environment_types/__type_4_recordedenvironment.rs"]
mod __type_4_recordedenvironment;
pub use self::__type_4_recordedenvironment::RecordedEnvironment;

impl Runner {
    pub fn config_home(self) -> HarnessConfigHome {
        match self {
            Self::ClaudeCode => HarnessConfigHome::Redirectable {
                var: "CLAUDE_CONFIG_DIR",
                dir_name: ".claude",
            },
            Self::Codex => HarnessConfigHome::Redirectable {
                var: "CODEX_HOME",
                dir_name: ".codex",
            },
            Self::CursorAgent => HarnessConfigHome::HomeRelative { dir_name: ".cursor" },
            Self::TrogonaiAgent => HarnessConfigHome::Redirectable {
                var: "TROGONAI_AGENT_HOME",
                dir_name: ".trogonai-agent",
            },
            Self::OpenCode => HarnessConfigHome::Redirectable {
                var: "OPENCODE_CONFIG_DIR",
                dir_name: ".config/opencode",
            },
            Self::Pi => HarnessConfigHome::Redirectable {
                var: "PI_CODING_AGENT_DIR",
                dir_name: ".pi/agent",
            },
        }
    }

    /// The variables a run needs to authenticate against this harness's model provider.
    ///
    /// Deliberately an explicit list rather than a vendor prefix. Running `trg` from
    /// inside an agent session puts that session's own identity in the environment,
    /// including a live IPC socket and token, and a prefix match would hand every run a
    /// channel back into the session that launched it.
    fn credential_vars(self) -> &'static [&'static str] {
        match self {
            Self::ClaudeCode => &[
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_AUTH_TOKEN",
                "ANTHROPIC_BASE_URL",
                "ANTHROPIC_CUSTOM_HEADERS",
                "CLAUDE_CODE_OAUTH_TOKEN",
                "CLAUDE_CODE_USE_BEDROCK",
                "CLAUDE_CODE_USE_VERTEX",
            ],
            Self::Codex => &[
                "CODEX_API_KEY",
                "CODEX_ACCESS_TOKEN",
                "OPENAI_API_KEY",
                "OPENAI_BASE_URL",
            ],
            Self::CursorAgent => &["CURSOR_API_KEY"],
            // The keys trogonai-agent's built-in routes read. A provider the operator declared names its
            // own variable, which `declared_credential_vars` adds.
            Self::TrogonaiAgent => &[
                "ANTHROPIC_API_KEY",
                "OPENROUTER_API_KEY",
                "OPENCODE_API_KEY",
                "AI_GATEWAY_API_KEY",
                "VERCEL_OIDC_TOKEN",
                "TROGONAI_AGENT_GATEWAY_BASE_URL",
            ],
            // The keys opencode's built-in providers read. A provider the operator declared
            // names its own variable, which `declared_credential_vars` adds.
            Self::OpenCode => &[
                "OPENCODE_API_KEY",
                "ANTHROPIC_API_KEY",
                "OPENAI_API_KEY",
                "OPENROUTER_API_KEY",
            ],
            // The keys pi's built-in providers read most often. A provider declared in
            // `models.json` names its own variable, which `declared_credential_vars` adds.
            Self::Pi => &[
                "ANTHROPIC_API_KEY",
                "OPENAI_API_KEY",
                "OPENROUTER_API_KEY",
                "GEMINI_API_KEY",
            ],
        }
    }

    /// The credential variables the host's own harness settings name, beyond the fixed
    /// list in `credential_vars`.
    ///
    /// trogonai-agent lets an operator declare a model provider whose key lives in any variable they
    /// choose (`providers.<id>.auth.env` in its profile `settings.json`), so no fixed list
    /// can name it. Only a variable a declared provider names is admitted, which is the
    /// variable trogonai-agent would read for that provider anyway; the rest of the environment stays
    /// cleared. A settings file that cannot be read admits nothing, so the run fails to
    /// authenticate rather than starting with a guess.
    fn declared_credential_vars(self, host: &BTreeMap<String, String>) -> Vec<String> {
        match self {
            Self::TrogonaiAgent => {
                let Some(settings) = self
                    .config_home()
                    .resolve_on_host(host)
                    .and_then(|home| std::fs::read_to_string(home.join(TROGONAI_AGENT_SETTINGS_FILE)).ok())
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                else {
                    return Vec::new();
                };
                settings
                    .get("providers")
                    .and_then(serde_json::Value::as_object)
                    .into_iter()
                    .flat_map(|providers| providers.values())
                    .filter_map(|provider| provider.get("auth")?.get("env")?.as_str())
                    .map(str::to_string)
                    .collect()
            }
            // A declared provider's options read a variable through `{env:NAME}`, written
            // anywhere in the config, so every such reference is admitted.
            Self::OpenCode => self
                .config_home()
                .resolve_on_host(host)
                .and_then(|home| std::fs::read_to_string(home.join(OPENCODE_CONFIG_FILE)).ok())
                .map(|text| opencode_env_references(&text))
                .unwrap_or_default(),
            // A provider in `models.json` reads its key, or a header value, through `$NAME`
            // or `${NAME}`, so every such reference is admitted.
            Self::Pi => self
                .config_home()
                .resolve_on_host(host)
                .and_then(|home| std::fs::read_to_string(home.join(PI_MODELS_FILE)).ok())
                .map(|text| pi_env_references(&text))
                .unwrap_or_default(),
            Self::ClaudeCode | Self::Codex | Self::CursorAgent => Vec::new(),
        }
    }

    /// The declared credential variables a run under `policy` is handed.
    ///
    /// An isolated opencode run carries only the members of `opencode.json` that sign it
    /// in. A `{env:NAME}` written anywhere else in the file, such as in an agent prompt or
    /// an MCP server's headers, belongs to configuration the run never sees, and admitting
    /// it would hand that value to the harness and every tool it starts. Every declared
    /// name is still left out of `env.json`, so this narrows only what the run is given.
    fn admitted_credential_vars(
        self,
        host: &BTreeMap<String, String>,
        policy: EnvironmentPolicy,
        declared: &[String],
    ) -> Vec<String> {
        if self != Self::OpenCode || policy != EnvironmentPolicy::Isolated {
            return declared.to_vec();
        }
        let Some(config) = self
            .config_home()
            .resolve_on_host(host)
            .and_then(|home| std::fs::read_to_string(home.join(OPENCODE_CONFIG_FILE)).ok())
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for member in OPENCODE_SIGN_IN_MEMBERS {
            if let Some(value) = config.get(*member) {
                names.extend(opencode_env_references(&value.to_string()));
            }
        }
        names
    }

    /// A variable that tells the harness where to look up credentials, independent of
    /// where its config home is.
    ///
    /// Some harnesses derive the identity of their credential store from the config home
    /// path, so redirecting the config home invalidates a working login. Where such a
    /// variable exists, an isolated run pins it to the host config home so the login
    /// survives the redirect.
    fn credential_locator_var(self) -> Option<&'static str> {
        match self {
            Self::ClaudeCode => Some("CLAUDE_SECURESTORAGE_CONFIG_DIR"),
            Self::Codex | Self::CursorAgent | Self::TrogonaiAgent | Self::OpenCode | Self::Pi => None,
        }
    }

    /// Entries inside the config home that an isolated run is given, so it can
    /// authenticate without also inheriting the skills, instructions, and MCP servers
    /// sitting beside them.
    fn auth_entries(self) -> &'static [AuthEntry] {
        match self {
            Self::ClaudeCode => &[AuthEntry::Whole(".credentials.json")],
            Self::Codex => &[AuthEntry::Whole("auth.json")],
            Self::CursorAgent => &[AuthEntry::Reduced {
                file: "cli-config.json",
                keep: &["authInfo"],
            }],
            // trogonai-agent keeps its providers beside its permissions, hooks, MCP servers, and saved
            // models in one `settings.json`. `providers` and `provider` are the route a run
            // signs in through, so they are the members kept; the saved model is not, so a run
            // names its model with `--runner-model`. `api-key` is the AI Gateway key `setup`
            // saves, a file holding nothing else.
            Self::TrogonaiAgent => &[
                AuthEntry::Reduced {
                    file: TROGONAI_AGENT_SETTINGS_FILE,
                    keep: &["providers", "provider"],
                },
                AuthEntry::Whole("api-key"),
            ],
            // opencode keeps its providers beside its permissions, agents, MCP servers and
            // plugins in one `opencode.json`. `provider` is the route a run signs in through
            // and `model` the default it names; keys `opencode auth` saves live in the data
            // directory instead, so an isolated run reads its key from the environment.
            Self::OpenCode => &[AuthEntry::Reduced {
                file: OPENCODE_CONFIG_FILE,
                keep: OPENCODE_SIGN_IN_MEMBERS,
            }],
            // pi keeps its provider routes in `models.json` and the keys `/login` saves in
            // `auth.json`, each holding nothing else; its `settings.json`, extensions, skills
            // and prompt templates stay behind, so a run names its model with
            // `--runner-model`.
            Self::Pi => &[AuthEntry::Whole(PI_MODELS_FILE), AuthEntry::Whole("auth.json")],
        }
    }
}

#[path = "environment_types/__type_5_authentry.rs"]
mod __type_5_authentry;
pub use self::__type_5_authentry::AuthEntry;

#[path = "environment_types/__type_6_runenvironment.rs"]
mod __type_6_runenvironment;
pub use self::__type_6_runenvironment::RunEnvironment;

/// Every `NAME` an opencode config reads through `{env:NAME}`.
fn opencode_env_references(config: &str) -> Vec<String> {
    config
        .split("{env:")
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name.trim())
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .map(str::to_string)
        .collect()
}

/// Every `NAME` a pi `models.json` reads through `$NAME` or `${NAME}`. `$$` is a literal
/// dollar sign, not a reference.
fn pi_env_references(config: &str) -> Vec<String> {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut names = Vec::new();
    let mut rest = config;
    while let Some(at) = rest.find('$') {
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('$') {
            rest = after;
            continue;
        }
        let (braced, body) = match rest.strip_prefix('{') {
            Some(body) => (true, body),
            None => (false, rest),
        };
        let name: String = body.chars().take_while(|c| is_name(*c)).collect();
        let closed = !braced || body[name.len()..].starts_with('}');
        if !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && closed {
            names.push(name);
        }
    }
    names
}

fn host_environment() -> BTreeMap<String, String> {
    std::env::vars().collect()
}

fn host_config_home_record(
    runner: Runner,
    host: &BTreeMap<String, String>,
    basis: ConfigHomeBasis,
) -> std::io::Result<Option<RecordedConfigHome>> {
    let Some(path) = runner.config_home().resolve_on_host(host) else {
        return Ok(None);
    };
    RecordedConfigHome::new(path, ConfigHomeOrigin::Host, basis).map(Some)
}

/// `Scrubbed` leaves the harness config home alone, so the variable that names it is on
/// the allowlist. Dropping it would not leave the config home alone: the harness would
/// fall back to the default under `HOME`, which is neither the operator's config home nor
/// a config home this run set up. `Isolated` overwrites the variable afterwards.
fn allowlisted(runner: Runner, host: &BTreeMap<String, String>, declared: &[String]) -> BTreeMap<String, String> {
    let locator = runner.credential_locator_var();
    let config_home_var = match runner.config_home() {
        HarnessConfigHome::Redirectable { var, .. } => Some(var),
        HarnessConfigHome::HomeRelative { .. } => None,
    };
    let named = PROCESS_VARS
        .iter()
        .chain(NETWORK_VARS.iter())
        .chain(runner.credential_vars().iter())
        .chain(locator.iter())
        .chain(config_home_var.iter())
        .copied()
        .chain(declared.iter().map(String::as_str));

    let mut vars: BTreeMap<String, String> = named
        .filter_map(|name| host.get_key_value(name))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();

    vars.extend(
        host.iter()
            .filter(|(key, _)| CLOUD_CREDENTIAL_PREFIXES.iter().any(|prefix| key.starts_with(prefix)))
            .map(|(key, value)| (key.clone(), value.clone())),
    );

    vars
}

fn link_auth_entries(runner: Runner, host_config_home: &Path, config_home: &Path) -> std::io::Result<()> {
    for entry in runner.auth_entries() {
        let source = host_config_home.join(entry.file());
        if !source.exists() {
            continue;
        }
        let destination = config_home.join(entry.file());
        if destination.symlink_metadata().is_ok() {
            continue;
        }
        entry.carry(&source, &destination)?;
    }
    Ok(())
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "environment_tests.rs"]
mod tests;
