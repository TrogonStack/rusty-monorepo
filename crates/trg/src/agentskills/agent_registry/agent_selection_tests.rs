use super::*;

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn star_selects_everything_without_validation() {
    let result = AgentSelection::parse(&strings(&["nonsense", "*"]), &AgentAllowList::default());
    assert_eq!(result, Ok(AgentSelection::All));
}

#[test]
fn named_agents_keep_order_and_drop_duplicates() {
    let result = AgentSelection::parse(&strings(&["codex", "amp", "codex"]), &AgentAllowList::default());
    assert_eq!(result, Ok(AgentSelection::Named(vec![AgentId::Codex, AgentId::Amp])));
}

#[test]
fn unknown_ids_are_rejected_including_prototype_names() {
    let result = AgentSelection::parse(
        &strings(&["codex", "constructor", "__proto__", "kimi-cli"]),
        &AgentAllowList::default(),
    );
    assert_eq!(
        result,
        Err(AgentSelectionError::InvalidAgents {
            invalid: strings(&["constructor", "__proto__", "kimi-cli"])
        })
    );
}

#[test]
fn invalid_ids_are_reported_before_disallowed_ones() {
    let allow = AgentAllowList {
        include: Some(strings(&["amp"])),
        exclude: Vec::new(),
    };
    let result = AgentSelection::parse(&strings(&["codex", "bogus"]), &allow);
    assert!(matches!(result, Err(AgentSelectionError::InvalidAgents { .. })));
}

#[test]
fn disallowed_agents_are_reported_together() {
    let allow = AgentAllowList {
        include: Some(strings(&["amp", "codex"])),
        exclude: strings(&["codex"]),
    };
    let result = AgentSelection::parse(&strings(&["amp", "codex", "cursor"]), &allow);
    assert_eq!(
        result,
        Err(AgentSelectionError::AgentNotAllowed {
            agents: vec![AgentId::Codex, AgentId::Cursor]
        })
    );
}

#[test]
fn allow_list_include_and_exclude_rules() {
    let open = AgentAllowList::default();
    assert!(open.allows(AgentId::Amp));
    let include = AgentAllowList {
        include: Some(strings(&["amp"])),
        exclude: Vec::new(),
    };
    assert!(include.allows(AgentId::Amp));
    assert!(!include.allows(AgentId::Codex));
    let exclude = AgentAllowList {
        include: None,
        exclude: strings(&["amp"]),
    };
    assert!(!exclude.allows(AgentId::Amp));
    assert!(exclude.allows(AgentId::Codex));
}
