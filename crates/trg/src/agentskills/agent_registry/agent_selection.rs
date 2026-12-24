use super::agent_id::AgentId;
use super::allow_list::AgentAllowList;
use super::constants::ALL_AGENTS_TOKEN;
use super::selection_error::AgentSelectionError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentSelection {
    All,
    Named(Vec<AgentId>),
}

impl AgentSelection {
    pub fn parse(values: &[String], allow: &AgentAllowList) -> Result<Self, AgentSelectionError> {
        if values.iter().any(|value| value == ALL_AGENTS_TOKEN) {
            return Ok(Self::All);
        }
        let invalid: Vec<String> = values
            .iter()
            .filter(|value| AgentId::from_slug(value).is_none())
            .cloned()
            .collect();
        if !invalid.is_empty() {
            return Err(AgentSelectionError::InvalidAgents { invalid });
        }
        let mut agents: Vec<AgentId> = Vec::new();
        let known_agents = values.iter().filter_map(|value| AgentId::from_slug(value));
        for agent in known_agents {
            if !agents.contains(&agent) {
                agents.push(agent);
            }
        }
        let disallowed: Vec<AgentId> = agents.iter().copied().filter(|agent| !allow.allows(*agent)).collect();
        if !disallowed.is_empty() {
            return Err(AgentSelectionError::AgentNotAllowed { agents: disallowed });
        }
        Ok(Self::Named(agents))
    }
}

#[cfg(test)]
#[path = "agent_selection_tests.rs"]
mod tests;
