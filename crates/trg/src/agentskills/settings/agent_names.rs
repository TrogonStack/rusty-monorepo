use crate::agentskills::agent_registry::agent_id::AgentId;
use crate::agentskills::agent_registry::suggestion::closest_agents;

pub fn known_agents() -> Vec<&'static str> {
    AgentId::all().map(AgentId::slug).collect()
}

pub fn closest_known_agents(wanted: &str) -> Vec<&'static str> {
    closest_agents(wanted, &known_agents())
}
