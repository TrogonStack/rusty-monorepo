use super::agent_id::AgentId;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentAllowList {
    pub include: Option<Vec<String>>,
    pub exclude: Vec<String>,
}

impl AgentAllowList {
    pub fn allows(&self, agent: AgentId) -> bool {
        let slug = agent.slug();
        let included = self
            .include
            .as_ref()
            .is_none_or(|include| include.iter().any(|entry| entry == slug));
        if !included {
            return false;
        }
        !self.exclude.iter().any(|entry| entry == slug)
    }
}
