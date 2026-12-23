use thiserror::Error;

use super::agent_id::AgentId;
use super::suggestion::closest_agents;

fn slugs(agents: &[AgentId]) -> String {
    agents.iter().map(|agent| agent.slug()).collect::<Vec<_>>().join(", ")
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AgentSelectionError {
    #[error("Invalid agents: {}", .invalid.join(", "))]
    InvalidAgents { invalid: Vec<String> },
    #[error("Not allowed by config.agents: {}", slugs(.agents))]
    AgentNotAllowed { agents: Vec<AgentId> },
    #[error("No allowed agents to target.")]
    NoTargetAgents,
    #[error("{} does not support global skill installation", .agent.display_name())]
    GlobalInstallUnsupported { agent: AgentId },
}

impl AgentSelectionError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidAgents { .. } => "SKILLS_INVALID_AGENTS",
            Self::AgentNotAllowed { .. } => "SKILLS_AGENT_NOT_ALLOWED",
            Self::NoTargetAgents => "SKILLS_NO_TARGET_AGENTS",
            Self::GlobalInstallUnsupported { .. } => "SKILLS_GLOBAL_INSTALL_UNSUPPORTED",
        }
    }

    pub fn fix(&self) -> Option<String> {
        match self {
            Self::InvalidAgents { invalid } => {
                let valid: Vec<&str> = AgentId::all().map(AgentId::slug).collect();
                let mut closest: Vec<&str> = Vec::new();
                for name in invalid {
                    for candidate in closest_agents(name, &valid) {
                        if !closest.contains(&candidate) {
                            closest.push(candidate);
                        }
                    }
                }
                let hint = if closest.is_empty() {
                    String::new()
                } else {
                    format!("Did you mean {}?\n", closest.join(", "))
                };
                Some(format!("{hint}Valid agents: {}", valid.join(", ")))
            }
            Self::NoTargetAgents => {
                Some("Name agents that config.agents allows, or widen config.agents.include.".to_string())
            }
            Self::AgentNotAllowed { .. } | Self::GlobalInstallUnsupported { .. } => None,
        }
    }
}

#[cfg(test)]
#[path = "selection_error_tests.rs"]
mod tests;
