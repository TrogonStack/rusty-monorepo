use super::*;
use crate::agentskills::agent_registry::testutil::{env_of, FakeFs};

fn detect(env: &[(&str, &str)]) -> Option<String> {
    let env = env_of(env);
    HostAgentName::detect(&env, &FakeFs::default()).map(|name| name.as_str().to_string())
}

#[test]
fn no_signals_means_no_host_agent() {
    assert_eq!(detect(&[]), None);
}

#[test]
fn cursor_requires_a_strong_signal() {
    assert_eq!(detect(&[("CURSOR_TRACE_ID", "x")]), None);
    assert_eq!(detect(&[("CURSOR_AGENT", "1")]), Some("cursor-cli".to_string()));
    assert_eq!(detect(&[("CURSOR_AGENT", "  ")]), None);
    assert_eq!(
        detect(&[("CURSOR_TRACE_ID", "x"), ("CURSOR_EXTENSION_HOST_ROLE", "agent-exec")]),
        Some("cursor-cli".to_string())
    );
    assert_eq!(
        detect(&[("CURSOR_TRACE_ID", "x"), ("CURSOR_EXTENSION_HOST_ROLE", "user")]),
        None
    );
}

#[test]
fn explicit_agent_variable_is_used_verbatim() {
    assert_eq!(
        detect(&[("AI_AGENT", " claude-code_2-1-326_agent ")]),
        Some("claude-code_2-1-326_agent".to_string())
    );
}

#[test]
fn well_known_variables() {
    assert_eq!(detect(&[("GEMINI_CLI", "1")]), Some("gemini".to_string()));
    assert_eq!(detect(&[("CODEX_THREAD_ID", "t")]), Some("codex".to_string()));
    assert_eq!(detect(&[("CLAUDECODE", "1")]), Some("claude".to_string()));
    assert_eq!(
        detect(&[("CLAUDECODE", "1"), ("CLAUDE_CODE_IS_COWORK", "1")]),
        Some("cowork".to_string())
    );
    assert_eq!(detect(&[("REPL_ID", "r")]), Some("replit".to_string()));
    assert_eq!(detect(&[("OPENCODE_CLIENT", "cli")]), Some("opencode".to_string()));
    assert_eq!(detect(&[("COPILOT_MODEL", "m")]), Some("github-copilot".to_string()));
}

#[test]
fn devin_is_detected_from_its_marker_dir() {
    let env = env_of(&[]);
    let fs = FakeFs::with_dirs(&["/opt/.devin"]);
    assert_eq!(
        HostAgentName::detect(&env, &fs).map(|n| n.as_str().to_string()),
        Some("devin".to_string())
    );
}

#[test]
fn names_map_to_agent_ids_with_version_suffixes_stripped() {
    let id = |name: &str| HostAgentName::new(name).agent_id();
    assert_eq!(id("claude-code_2-1-326_agent"), Some(AgentId::ClaudeCode));
    assert_eq!(id("claude"), Some(AgentId::ClaudeCode));
    assert_eq!(id("cowork"), Some(AgentId::ClaudeCode));
    assert_eq!(id("cursor-cli"), Some(AgentId::Cursor));
    assert_eq!(id("devin"), Some(AgentId::Universal));
    assert_eq!(id("gemini"), Some(AgentId::GeminiCli));
    assert_eq!(id("augment-cli"), Some(AgentId::Augment));
    assert_eq!(id("github-copilot"), Some(AgentId::GithubCopilot));
    assert_eq!(id("mystery"), None);
    assert_eq!(id(""), None);
}
