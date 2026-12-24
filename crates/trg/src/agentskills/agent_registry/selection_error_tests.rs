use super::*;

#[test]
fn invalid_agents_message_code_and_fix() {
    let error = AgentSelectionError::InvalidAgents {
        invalid: vec!["clod".to_string(), "zzz".to_string()],
    };
    assert_eq!(error.code(), "SKILLS_INVALID_AGENTS");
    assert_eq!(error.to_string(), "Invalid agents: clod, zzz");
    let fix = error.fix().expect("fix");
    assert!(fix.starts_with("Valid agents: aider-desk, amp, antigravity"), "{fix}");
    assert!(fix.ends_with(", adal, universal"), "{fix}");
}

#[test]
fn invalid_agents_fix_suggests_close_ids() {
    let error = AgentSelectionError::InvalidAgents {
        invalid: vec!["claude".to_string()],
    };
    let fix = error.fix().expect("fix");
    assert!(fix.starts_with("Did you mean claude-code?\nValid agents: "), "{fix}");
}

#[test]
fn not_allowed_message_and_code() {
    let error = AgentSelectionError::AgentNotAllowed {
        agents: vec![AgentId::Amp, AgentId::Codex],
    };
    assert_eq!(error.code(), "SKILLS_AGENT_NOT_ALLOWED");
    assert_eq!(error.to_string(), "Not allowed by config.agents: amp, codex");
    assert_eq!(error.fix(), None);
}

#[test]
fn no_target_agents_message_code_and_fix() {
    let error = AgentSelectionError::NoTargetAgents;
    assert_eq!(error.code(), "SKILLS_NO_TARGET_AGENTS");
    assert_eq!(error.to_string(), "No allowed agents to target.");
    assert_eq!(
        error.fix().as_deref(),
        Some("Name agents that config.agents allows, or widen config.agents.include.")
    );
}

#[test]
fn global_unsupported_uses_the_display_name() {
    let error = AgentSelectionError::GlobalInstallUnsupported {
        agent: AgentId::Promptscript,
    };
    assert_eq!(error.code(), "SKILLS_GLOBAL_INSTALL_UNSUPPORTED");
    assert_eq!(
        error.to_string(),
        "PromptScript does not support global skill installation"
    );
}
