use super::agent_env::AgentEnv;
use super::agent_id::AgentId;
use super::constants::DEVIN_MARKER;
use crate::fs::FileSystem;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAgentName(String);

impl HostAgentName {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn agent_id(&self) -> Option<AgentId> {
        let name = self.0.as_str();
        lookup(name).or_else(|| lookup(name.split('_').next().unwrap_or(name)))
    }

    pub fn detect(env: &dyn AgentEnv, fs: &dyn FileSystem) -> Option<Self> {
        let detected = detect_raw(env, fs)?;
        let strong_cursor = env.non_empty("CURSOR_AGENT").is_some()
            || env.var("CURSOR_EXTENSION_HOST_ROLE").as_deref() == Some("agent-exec");
        match detected.as_str() {
            "cursor" | "cursor-cli" if !strong_cursor => None,
            "cursor" => Some(Self::new("cursor-cli")),
            _ => Some(Self::new(detected)),
        }
    }
}

fn lookup(name: &str) -> Option<AgentId> {
    Some(match name {
        "cursor" | "cursor-cli" => AgentId::Cursor,
        "claude" | "claude-code" | "cowork" => AgentId::ClaudeCode,
        "devin" => AgentId::Universal,
        "replit" => AgentId::Replit,
        "gemini" => AgentId::GeminiCli,
        "codex" => AgentId::Codex,
        "antigravity" => AgentId::Antigravity,
        "augment-cli" => AgentId::Augment,
        "opencode" => AgentId::Opencode,
        "github-copilot" => AgentId::GithubCopilot,
        _ => return None,
    })
}

fn is_set(env: &dyn AgentEnv, key: &str) -> bool {
    env.var(key).is_some_and(|value| !value.is_empty())
}

fn detect_raw(env: &dyn AgentEnv, fs: &dyn FileSystem) -> Option<String> {
    let named = |name: &str| Some(name.to_string());
    if let Some(explicit) = env.var("AI_AGENT").filter(|v| !v.is_empty()) {
        let name = explicit.trim();
        if !name.is_empty() {
            return match name {
                "github-copilot" | "github-copilot-cli" => named("github-copilot"),
                other => named(other),
            };
        }
    }
    if is_set(env, "CURSOR_TRACE_ID") {
        return named("cursor");
    }
    if is_set(env, "CURSOR_AGENT") || env.var("CURSOR_EXTENSION_HOST_ROLE").as_deref() == Some("agent-exec") {
        return named("cursor-cli");
    }
    if is_set(env, "GEMINI_CLI") {
        return named("gemini");
    }
    if ["CODEX_SANDBOX", "CODEX_CI", "CODEX_THREAD_ID"]
        .iter()
        .any(|key| is_set(env, key))
    {
        return named("codex");
    }
    if is_set(env, "ANTIGRAVITY_AGENT") {
        return named("antigravity");
    }
    if is_set(env, "AUGMENT_AGENT") {
        return named("augment-cli");
    }
    if env.var("OPENCODE").as_deref() == Some("1") || is_set(env, "OPENCODE_CLIENT") {
        return named("opencode");
    }
    if is_set(env, "CLAUDECODE") || is_set(env, "CLAUDE_CODE") {
        return if is_set(env, "CLAUDE_CODE_IS_COWORK") {
            named("cowork")
        } else {
            named("claude")
        };
    }
    if is_set(env, "REPL_ID") {
        return named("replit");
    }
    if ["COPILOT_MODEL", "COPILOT_ALLOW_ALL", "COPILOT_GITHUB_TOKEN"]
        .iter()
        .any(|key| is_set(env, key))
    {
        return named("github-copilot");
    }
    fs.exists(Path::new(DEVIN_MARKER)).then(|| "devin".to_string())
}

#[cfg(test)]
#[path = "host_agent_tests.rs"]
mod tests;
