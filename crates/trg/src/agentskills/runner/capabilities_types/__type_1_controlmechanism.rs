#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The concrete shape of a control once a harness offers it: a flag, a subcommand, an
/// env var, or a fact the harness simply reports. Kept apart from `ControlSupport` so the
/// question "what does the harness expose" has a value even when trg does not drive it.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ControlMechanism {
    Flag(&'static str),
    Subcommand(&'static str),
    EnvVar(&'static str),
    Reported,
    /// A flag whose effect only holds while a second, guarding flag is also present.
    ///
    /// `--mcp-config` alone still lets claude-code fall back to whatever MCP servers are
    /// configured on the operator's machine; `--strict-mcp-config` is what makes the
    /// declared config the whole story. The two only mean anything together, so they are one
    /// mechanism, not two cells' worth of flags smuggled into one.
    GuardedFlag {
        value: &'static str,
        guard: &'static str,
    },
    /// A control delivered by writing a file into the harness's config home rather than by
    /// anything on the command line.
    ///
    /// It carries no exclusivity of its own: whatever the config home already held is
    /// still in force, so a run only gets what it declared when it owns that home.
    ConfigFile {
        home_var: &'static str,
        file: &'static str,
    },
}

impl ControlMechanism {
    pub(super) fn describe(self) -> String {
        match self {
            Self::Flag(flag) => format!("`{flag}`"),
            Self::Subcommand(subcommand) => format!("`{subcommand}` subcommand"),
            Self::EnvVar(var) => format!("`{var}`"),
            Self::Reported => "reported".to_string(),
            Self::GuardedFlag { value, guard } => format!("`{value}` (guarded by `{guard}`)"),
            Self::ConfigFile { home_var, file } => format!("`{file}` in `${home_var}`"),
        }
    }
}
