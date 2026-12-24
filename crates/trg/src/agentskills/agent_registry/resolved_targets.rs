use super::agent_id::AgentId;
use super::allow_list::AgentAllowList;
use super::selection_error::AgentSelectionError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTargets {
    pub targets: Vec<AgentId>,
    pub rejected: Vec<(AgentId, AgentSelectionError)>,
}

impl ResolvedTargets {
    pub fn resolve(
        candidates: &[AgentId],
        allow: &AgentAllowList,
        global: bool,
        named: bool,
    ) -> Result<Self, AgentSelectionError> {
        let mut targets = Vec::new();
        let mut rejected = Vec::new();
        for &agent in candidates {
            let failure = if !allow.allows(agent) {
                Some(AgentSelectionError::AgentNotAllowed { agents: vec![agent] })
            } else if global && !agent.spec().supports_global_install() {
                Some(AgentSelectionError::GlobalInstallUnsupported { agent })
            } else {
                None
            };
            match failure {
                Some(error) => {
                    if named {
                        rejected.push((agent, error));
                    }
                }
                None => targets.push(agent),
            }
        }
        if targets.is_empty() {
            return Err(AgentSelectionError::NoTargetAgents);
        }
        Ok(Self { targets, rejected })
    }
}

#[cfg(test)]
#[path = "resolved_targets_tests.rs"]
mod tests;
