use super::agent_id::AgentId;

pub const AGENT_COUNT: usize = 78;

pub const ALL_AGENTS_TOKEN: &str = "*";

pub const CANONICAL_SKILLS_DIR: &str = ".agents/skills";

pub const EVE_SUBAGENTS_DIR: &str = "agent/subagents";

pub const OPENCLAW_STATE_DIRS: [&str; 3] = [".openclaw", ".clawdbot", ".moltbot"];

pub const UNIVERSAL_AGENT: AgentId = AgentId::Universal;

pub const DEFAULT_SELECTED_AGENTS: [AgentId; 4] =
    [AgentId::ClaudeCode, AgentId::Opencode, AgentId::Codex, AgentId::Grok];

pub const DEVIN_MARKER: &str = "/opt/.devin";

pub const ENV_SIGNALS: [(&[&str], &str); 10] = [
    (&["CURSOR_TRACE_ID"], "cursor"),
    (&["CURSOR_AGENT"], "cursor-cli"),
    (&["GEMINI_CLI"], "gemini"),
    (&["CODEX_SANDBOX", "CODEX_CI", "CODEX_THREAD_ID"], "codex"),
    (&["ANTIGRAVITY_AGENT"], "antigravity"),
    (&["AUGMENT_AGENT"], "augment-cli"),
    (&["OPENCODE_CLIENT"], "opencode"),
    (&["CLAUDECODE", "CLAUDE_CODE"], "claude"),
    (&["REPL_ID"], "replit"),
    (
        &["COPILOT_MODEL", "COPILOT_ALLOW_ALL", "COPILOT_GITHUB_TOKEN"],
        "github-copilot",
    ),
];

#[cfg(test)]
pub const HOME: &str = "/home/u";

#[cfg(test)]
pub const CWD: &str = "/work/app";
