//! What each harness can be told to do, declared once rather than scattered across every
//! call site that needs to know.
//!
//! Every cell in the table below was read off the harness's own `--help` on 2026-09-12,
//! except the codex `mcp servers` cell, read off `codex mcp add --help` on 2026-09-14
//! together with a verified round trip of the `config.toml` that subcommand writes. A
//! cell may only change when the harness's own help output or the config file shape it
//! documents changes; it must never be inferred from another harness or extrapolated from
//! behaviour that was not read off the harness directly.
//!
//! codex publishes no counterpart to claude-code's `--strict-mcp-config`: `-c` merges into
//! the config home rather than replacing it, so the operator's own MCP servers stay live
//! beside anything trg adds. That is why the codex `mcp servers` cell is only honoured
//! where trg owns the config home, which is what `--environment isolated` creates.
//!
//! claude-code's `--max-turns` is the one cell its `--help` does not list: the flag is
//! hidden there, and was read instead off a `claude -p` run on 2026-10-11 (version
//! 2.1.283) that accepted it where an unknown option is refused outright.
//!
//! The trogonai-agent column was read on 2026-11-25 off `trogonai-agent ask --help` together with the
//! `ask` reference in the trogonai-agent repository (`docs/reference/headless-output.md`), since
//! `--help` lists neither `--output-format` nor `--permission-mode` nor the `--allow`
//! rules. `--permission-mode` was checked the way `--max-turns` was: `ask` accepted `auto`
//! and `yolo` and refused an unknown value with its usage error.

use super::Runner;
use ControlMechanism::{ConfigFile, EnvVar, Flag, GuardedFlag, Reported, Subcommand};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum HarnessControl {
    ToolAllowlist,
    TurnCap,
    SystemPromptAppend,
    McpServers,
    SandboxLevels,
    ConversationResume,
    ConversationSeeding,
    RunScopedConfigHome,
    CostReporting,
}

impl HarnessControl {
    pub const ALL: [HarnessControl; 9] = [
        Self::ToolAllowlist,
        Self::TurnCap,
        Self::SystemPromptAppend,
        Self::McpServers,
        Self::SandboxLevels,
        Self::ConversationResume,
        Self::ConversationSeeding,
        Self::RunScopedConfigHome,
        Self::CostReporting,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ToolAllowlist => "tool allowlist",
            Self::TurnCap => "turn cap",
            Self::SystemPromptAppend => "system prompt append",
            Self::McpServers => "mcp servers",
            Self::SandboxLevels => "sandbox levels",
            Self::ConversationResume => "conversation resume",
            Self::ConversationSeeding => "conversation seeding",
            Self::RunScopedConfigHome => "run-scoped config home",
            Self::CostReporting => "cost reporting",
        }
    }
}

#[path = "capabilities_types/__type_1_controlmechanism.rs"]
mod __type_1_controlmechanism;
pub use self::__type_1_controlmechanism::ControlMechanism;

#[path = "capabilities_types/__type_2_controlsupport.rs"]
mod __type_2_controlsupport;
pub use self::__type_2_controlsupport::ControlSupport;

impl Runner {
    pub fn support(self, control: HarnessControl) -> ControlSupport {
        match (self, control) {
            (Self::ClaudeCode, HarnessControl::ToolAllowlist) => ControlSupport::Driven(Flag("--allowedTools")),
            (Self::ClaudeCode, HarnessControl::TurnCap) => ControlSupport::Driven(Flag("--max-turns")),
            (Self::ClaudeCode, HarnessControl::SystemPromptAppend) => {
                ControlSupport::Driven(Flag("--append-system-prompt"))
            }
            (Self::ClaudeCode, HarnessControl::McpServers) => ControlSupport::Driven(GuardedFlag {
                value: "--mcp-config",
                guard: "--strict-mcp-config",
            }),
            (Self::ClaudeCode, HarnessControl::SandboxLevels) => ControlSupport::Driven(Flag("--permission-mode")),
            (Self::ClaudeCode, HarnessControl::ConversationResume) => ControlSupport::Offered(Flag("--resume")),
            // `--input-format stream-json` looked like a candidate, but every "user" event
            // it is given re-runs as a live model turn and any scripted "assistant" event
            // is discarded, so it cannot adopt a case-authored transcript as history that
            // already happened. Nothing in claude's `--help` output does that.
            (Self::ClaudeCode, HarnessControl::ConversationSeeding) => ControlSupport::Absent,
            (Self::ClaudeCode, HarnessControl::RunScopedConfigHome) => {
                ControlSupport::Driven(EnvVar("CLAUDE_CONFIG_DIR"))
            }
            (Self::ClaudeCode, HarnessControl::CostReporting) => ControlSupport::Driven(Reported),

            (Self::Codex, HarnessControl::ToolAllowlist) => ControlSupport::Absent,
            (Self::Codex, HarnessControl::TurnCap) => ControlSupport::Absent,
            (Self::Codex, HarnessControl::SystemPromptAppend) => ControlSupport::Absent,
            (Self::Codex, HarnessControl::McpServers) => ControlSupport::Driven(ConfigFile {
                home_var: "CODEX_HOME",
                file: "config.toml",
            }),
            (Self::Codex, HarnessControl::SandboxLevels) => ControlSupport::Driven(Flag("-s")),
            (Self::Codex, HarnessControl::ConversationResume) => ControlSupport::Offered(Subcommand("resume")),
            // `codex exec resume` only replays a session codex itself recorded; there is no
            // flag or subcommand that ingests an arbitrary transcript.
            (Self::Codex, HarnessControl::ConversationSeeding) => ControlSupport::Absent,
            (Self::Codex, HarnessControl::RunScopedConfigHome) => ControlSupport::Driven(EnvVar("CODEX_HOME")),
            (Self::Codex, HarnessControl::CostReporting) => ControlSupport::Absent,

            (Self::CursorAgent, HarnessControl::ToolAllowlist) => ControlSupport::Absent,
            (Self::CursorAgent, HarnessControl::TurnCap) => ControlSupport::Absent,
            (Self::CursorAgent, HarnessControl::SystemPromptAppend) => ControlSupport::Absent,
            (Self::CursorAgent, HarnessControl::McpServers) => ControlSupport::Absent,
            // cursor-agent accepts a sandbox level through --force, but it is the CLI's
            // only documented non-interactive grant: both permission grants collapse onto
            // this one flag rather than onto two distinct levels.
            (Self::CursorAgent, HarnessControl::SandboxLevels) => ControlSupport::Driven(Flag("--force")),
            (Self::CursorAgent, HarnessControl::ConversationResume) => ControlSupport::Offered(Flag("--resume")),
            // `--resume`/`--continue` only reopen a chat cursor-agent itself recorded; there
            // is no flag that ingests an arbitrary transcript.
            (Self::CursorAgent, HarnessControl::ConversationSeeding) => ControlSupport::Absent,
            (Self::CursorAgent, HarnessControl::RunScopedConfigHome) => ControlSupport::Absent,
            (Self::CursorAgent, HarnessControl::CostReporting) => ControlSupport::Absent,

            // trogonai-agent's `--allow` and `--deny` rules are matched against a permission category
            // and a target, not against a list of tool names, and full access applies no
            // rule at all, so a tool grant has nothing it could be translated into.
            (Self::TrogonaiAgent, HarnessControl::ToolAllowlist) => ControlSupport::Offered(Flag("--allow")),
            // trogonai-agent caps the steps of a turn through this variable or `max_agent_steps` in
            // settings, but a trogonai-agent step is not one model call, so trg counts the turns itself.
            (Self::TrogonaiAgent, HarnessControl::TurnCap) => {
                ControlSupport::Offered(EnvVar("TROGONAI_AGENT_MAX_AGENT_STEPS"))
            }
            // `--system` replaces the system prompt trogonai-agent assembles rather than appending to it.
            (Self::TrogonaiAgent, HarnessControl::SystemPromptAppend) => ControlSupport::Absent,
            // trogonai-agent reads MCP servers from its settings and the workspace's own files; nothing
            // on the `ask` command line names a server table.
            (Self::TrogonaiAgent, HarnessControl::McpServers) => ControlSupport::Absent,
            (Self::TrogonaiAgent, HarnessControl::SandboxLevels) => ControlSupport::Driven(Flag("--permission-mode")),
            (Self::TrogonaiAgent, HarnessControl::ConversationResume) => ControlSupport::Offered(Flag("--resume")),
            // `--resume` only reopens a session trogonai-agent itself saved; nothing ingests an
            // arbitrary transcript.
            (Self::TrogonaiAgent, HarnessControl::ConversationSeeding) => ControlSupport::Absent,
            (Self::TrogonaiAgent, HarnessControl::RunScopedConfigHome) => {
                ControlSupport::Driven(EnvVar("TROGONAI_AGENT_HOME"))
            }
            // The result carries token counts only; what a provider charged stays in trogonai-agent's
            // own usage ledger.
            (Self::TrogonaiAgent, HarnessControl::CostReporting) => ControlSupport::Absent,
            // opencode narrows tools through `permission` and `tools` in its config, and
            // nothing on the `run` command line names one.
            (Self::OpenCode, HarnessControl::ToolAllowlist) => ControlSupport::Absent,
            // An agent's `steps` in the config caps its tool-calling iterations; `run` takes
            // no flag for it, so trg counts the turns itself.
            (Self::OpenCode, HarnessControl::TurnCap) => ControlSupport::Absent,
            // An agent's `prompt` replaces the system prompt rather than appending to it.
            (Self::OpenCode, HarnessControl::SystemPromptAppend) => ControlSupport::Absent,
            // opencode reads MCP servers from its config files only.
            (Self::OpenCode, HarnessControl::McpServers) => ControlSupport::Absent,
            // `--auto` approves every request no rule denies; without it opencode refuses
            // what it would have asked about, so only the unrestricted grant passes a flag.
            (Self::OpenCode, HarnessControl::SandboxLevels) => ControlSupport::Driven(Flag("--auto")),
            (Self::OpenCode, HarnessControl::ConversationResume) => ControlSupport::Offered(Flag("--session")),
            // `--session` and `--fork` reopen sessions opencode saved; nothing ingests an
            // arbitrary transcript.
            (Self::OpenCode, HarnessControl::ConversationSeeding) => ControlSupport::Absent,
            (Self::OpenCode, HarnessControl::RunScopedConfigHome) => {
                ControlSupport::Driven(EnvVar("OPENCODE_CONFIG_DIR"))
            }
            // Each step carries a `cost`, priced from opencode's model catalogue, which
            // prices a provider the operator declared at zero, so it is not a price trg
            // can report.
            (Self::OpenCode, HarnessControl::CostReporting) => ControlSupport::Absent,
            // `--tools` takes an allowlist of tool names, but trg's grants name tools in
            // claude-code's vocabulary, so nothing translates one into the other yet.
            (Self::Pi, HarnessControl::ToolAllowlist) => ControlSupport::Offered(Flag("--tools")),
            // pi has no cap on the model calls of a run; trg counts the turns itself.
            (Self::Pi, HarnessControl::TurnCap) => ControlSupport::Absent,
            (Self::Pi, HarnessControl::SystemPromptAppend) => ControlSupport::Offered(Flag("--append-system-prompt")),
            // pi reads MCP servers from its own config, which `pi mcp` manages.
            (Self::Pi, HarnessControl::McpServers) => ControlSupport::Absent,
            // pi has no permission system: every tool it offers runs without asking.
            (Self::Pi, HarnessControl::SandboxLevels) => ControlSupport::Absent,
            (Self::Pi, HarnessControl::ConversationResume) => ControlSupport::Offered(Flag("--session")),
            // `--fork` copies a session pi saved; nothing ingests an arbitrary transcript.
            (Self::Pi, HarnessControl::ConversationSeeding) => ControlSupport::Absent,
            (Self::Pi, HarnessControl::RunScopedConfigHome) => ControlSupport::Driven(EnvVar("PI_CODING_AGENT_DIR")),
            // Each message carries a cost priced from pi's model catalogue, which prices a
            // provider the operator declared at zero, so it is not a price trg can report.
            (Self::Pi, HarnessControl::CostReporting) => ControlSupport::Absent,
        }
    }

    pub fn unsupported_reason(self, control: HarnessControl) -> String {
        format!("the {} harness offers no {}", self.display_name(), control.label())
    }
}

#[cfg(test)]
#[path = "capabilities_tests.rs"]
mod tests;
