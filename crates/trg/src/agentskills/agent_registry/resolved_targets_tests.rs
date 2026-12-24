use super::*;

fn only(agents: &[&str]) -> AgentAllowList {
    AgentAllowList {
        include: Some(agents.iter().map(|a| (*a).to_string()).collect()),
        exclude: Vec::new(),
    }
}

#[test]
fn allowed_agents_become_targets() {
    let resolved = ResolvedTargets::resolve(&[AgentId::Codex, AgentId::Amp], &AgentAllowList::default(), false, true)
        .expect("targets");
    assert_eq!(resolved.targets, vec![AgentId::Codex, AgentId::Amp]);
    assert!(resolved.rejected.is_empty());
}

#[test]
fn named_rejections_are_recorded_with_their_reason() {
    let resolved = ResolvedTargets::resolve(
        &[AgentId::Codex, AgentId::Amp, AgentId::Replit],
        &only(&["codex", "replit"]),
        true,
        true,
    )
    .expect("targets");
    assert_eq!(resolved.targets, vec![AgentId::Codex]);
    assert_eq!(
        resolved.rejected,
        vec![
            (
                AgentId::Amp,
                AgentSelectionError::AgentNotAllowed {
                    agents: vec![AgentId::Amp]
                }
            ),
            (
                AgentId::Replit,
                AgentSelectionError::GlobalInstallUnsupported { agent: AgentId::Replit }
            ),
        ]
    );
}

#[test]
fn unnamed_rejections_are_dropped_silently() {
    let resolved = ResolvedTargets::resolve(&[AgentId::Codex, AgentId::Eve], &AgentAllowList::default(), true, false)
        .expect("targets");
    assert_eq!(resolved.targets, vec![AgentId::Codex]);
    assert!(resolved.rejected.is_empty());
}

#[test]
fn no_remaining_targets_is_an_error() {
    let result = ResolvedTargets::resolve(&[AgentId::Eve], &AgentAllowList::default(), true, true);
    assert_eq!(result, Err(AgentSelectionError::NoTargetAgents));
    let none = ResolvedTargets::resolve(&[], &AgentAllowList::default(), false, false);
    assert_eq!(none, Err(AgentSelectionError::NoTargetAgents));
}
