use super::*;
use crate::agentskills::agent_registry::platform::Platform;
use crate::agentskills::agent_registry::testutil::{env_of, machine, FakeFs, CWD};
use std::path::Path;

#[test]
fn ensure_universal_agents_appends_canonical_readers_once() {
    let result = ensure_universal_agents(&[AgentId::ClaudeCode, AgentId::Codex]);
    assert_eq!(result[0], AgentId::ClaudeCode);
    assert_eq!(result[1], AgentId::Codex);
    assert_eq!(result.iter().filter(|a| **a == AgentId::Codex).count(), 1);
    assert!(result.contains(&AgentId::Amp));
    assert!(!result.contains(&AgentId::Antigravity));
    assert!(!result.contains(&AgentId::Replit));
    assert!(!result.contains(&AgentId::Universal));
    assert!(!result.contains(&AgentId::Openclaw));
}

#[test]
fn skip_keeps_everything_for_project_installs() {
    let list = [AgentId::Eve, AgentId::Codex];
    assert_eq!(
        skip_agents_without_global_dir(&list, false, &[]),
        (list.to_vec(), vec![])
    );
}

#[test]
fn skip_drops_unsupported_agents_that_were_not_named() {
    let list = [AgentId::Eve, AgentId::Codex, AgentId::Replit];
    assert_eq!(
        skip_agents_without_global_dir(&list, true, &[]),
        (vec![AgentId::Codex], vec![AgentId::Eve, AgentId::Replit])
    );
}

#[test]
fn skip_keeps_explicitly_selected_agents() {
    let list = [AgentId::Eve, AgentId::Codex];
    assert_eq!(
        skip_agents_without_global_dir(&list, true, &[AgentId::Eve]),
        (list.to_vec(), vec![])
    );
}

#[test]
fn skip_leaves_the_list_when_no_agent_supports_global() {
    let list = [AgentId::Eve, AgentId::Replit];
    assert_eq!(
        skip_agents_without_global_dir(&list, true, &[]),
        (list.to_vec(), vec![])
    );
}

#[test]
fn host_agent_wins_and_gets_universal_agents() {
    let env = env_of(&[]);
    let fs = FakeFs::default();
    let machine = machine(&env, &fs, Platform::Linux);
    let targets = non_interactive_target_agents(
        &machine,
        Path::new(CWD),
        Some(AgentId::ClaudeCode),
        true,
        &AgentAllowList::default(),
    );
    assert_eq!(targets, ensure_universal_agents(&[AgentId::ClaudeCode]));
}

#[test]
fn host_agent_filtered_out_falls_through_to_detection() {
    let env = env_of(&[]);
    let fs = FakeFs::with_dirs(&["/home/u/.cursor"]);
    let machine = machine(&env, &fs, Platform::Linux);
    let allow = AgentAllowList {
        include: Some(vec!["cursor".to_string()]),
        exclude: Vec::new(),
    };
    let targets = non_interactive_target_agents(&machine, Path::new(CWD), Some(AgentId::ClaudeCode), true, &allow);
    assert_eq!(targets, vec![AgentId::Cursor]);
}

#[test]
fn project_exclusive_agent_is_preferred_when_detected() {
    let env = env_of(&[]);
    let fs = FakeFs::with_dirs(&["/work/app/agent", "/home/u/.cursor"]);
    fs.add_file("/work/app/package.json", r#"{"dependencies":{"eve":"1"}}"#);
    let machine = machine(&env, &fs, Platform::Linux);
    let preferred = non_interactive_target_agents(&machine, Path::new(CWD), None, true, &AgentAllowList::default());
    assert_eq!(preferred, vec![AgentId::Eve]);
    let not_preferred =
        non_interactive_target_agents(&machine, Path::new(CWD), None, false, &AgentAllowList::default());
    assert!(not_preferred.contains(&AgentId::Eve));
    assert!(not_preferred.contains(&AgentId::Cursor));
    assert!(not_preferred.contains(&AgentId::Codex));
}

#[test]
fn detected_agents_get_universal_agents_and_nothing_detected_means_all() {
    let env = env_of(&[]);
    let fs = FakeFs::with_dirs(&["/home/u/.aider-desk"]);
    let machine = machine(&env, &fs, Platform::Linux);
    let detected = non_interactive_target_agents(&machine, Path::new(CWD), None, true, &AgentAllowList::default());
    assert_eq!(detected[0], AgentId::AiderDesk);
    assert!(detected.contains(&AgentId::Codex));
    assert!(detected.len() < 78);
    let empty = FakeFs::default();
    let machine = super::super::testutil::machine(&env, &empty, Platform::Linux);
    let all = non_interactive_target_agents(&machine, Path::new(CWD), None, true, &AgentAllowList::default());
    assert_eq!(all.len(), 78);
    let allow = AgentAllowList {
        include: None,
        exclude: vec!["universal".to_string()],
    };
    let filtered = non_interactive_target_agents(&machine, Path::new(CWD), None, true, &allow);
    assert_eq!(filtered.len(), 77);
}
