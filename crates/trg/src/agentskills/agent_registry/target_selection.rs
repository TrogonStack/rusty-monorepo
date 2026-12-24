use std::path::Path;

use super::agent_id::AgentId;
use super::allow_list::AgentAllowList;
use super::machine::Machine;
use super::registry::{detect_installed, universal_agents};
use super::table::AGENTS;

pub fn ensure_universal_agents(agents: &[AgentId]) -> Vec<AgentId> {
    let mut out: Vec<AgentId> = Vec::new();
    let canonical = universal_agents()
        .into_iter()
        .filter(|agent| agent.spec().reads_canonical_globally());
    for agent in agents.iter().copied().chain(canonical) {
        if !out.contains(&agent) {
            out.push(agent);
        }
    }
    out
}

pub fn skip_agents_without_global_dir(
    agents: &[AgentId],
    global: bool,
    explicitly_selected: &[AgentId],
) -> (Vec<AgentId>, Vec<AgentId>) {
    if !global {
        return (agents.to_vec(), Vec::new());
    }
    let keep = |agent: &AgentId| agent.spec().supports_global_install() || explicitly_selected.contains(agent);
    let skipped: Vec<AgentId> = agents.iter().copied().filter(|a| !keep(a)).collect();
    if skipped.is_empty() || !agents.iter().any(|a| a.spec().supports_global_install()) {
        return (agents.to_vec(), Vec::new());
    }
    (agents.iter().copied().filter(keep).collect(), skipped)
}

pub fn non_interactive_target_agents(
    machine: &Machine<'_>,
    project_root: &Path,
    host: Option<AgentId>,
    prefer_project_exclusive: bool,
    allow: &AgentAllowList,
) -> Vec<AgentId> {
    let allowed = |agent: &AgentId| allow.allows(*agent);
    if let Some(host) = host {
        let targets: Vec<AgentId> = ensure_universal_agents(&[host]).into_iter().filter(allowed).collect();
        if !targets.is_empty() {
            return targets;
        }
    }
    let installed = detect_installed(machine, project_root);
    if prefer_project_exclusive {
        let exclusive = installed
            .iter()
            .find(|agent| agent.spec().project_exclusive && allowed(agent));
        if let Some(exclusive) = exclusive {
            return vec![*exclusive];
        }
    }
    let detected: Vec<AgentId> = if installed.is_empty() {
        Vec::new()
    } else {
        ensure_universal_agents(&installed)
            .into_iter()
            .filter(allowed)
            .collect()
    };
    if detected.is_empty() {
        AGENTS.iter().map(|spec| spec.id).filter(allowed).collect()
    } else {
        detected
    }
}

#[cfg(test)]
#[path = "target_selection_tests.rs"]
mod tests;
