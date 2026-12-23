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

#[cfg(test)]
pub const HOME: &str = "/home/u";

#[cfg(test)]
pub const CWD: &str = "/work/app";
