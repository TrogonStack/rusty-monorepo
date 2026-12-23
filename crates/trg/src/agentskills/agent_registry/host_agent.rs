use super::agent_env::AgentEnv;
use super::agent_id::AgentId;
use super::constants::{DEVIN_MARKER, ENV_SIGNALS};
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
    if let Some(explicit) = env
        .var("AI_AGENT")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
    {
        return Some(explicit);
    }
    for (keys, name) in ENV_SIGNALS.iter() {
        if keys.iter().any(|key| is_set(env, key)) {
            if *name == "claude" && is_set(env, "CLAUDE_CODE_IS_COWORK") {
                return Some("cowork".to_string());
            }
            return Some((*name).to_string());
        }
    }
    fs.exists(Path::new(DEVIN_MARKER)).then(|| "devin".to_string())
}

#[cfg(test)]
#[path = "host_agent_tests.rs"]
mod tests;
