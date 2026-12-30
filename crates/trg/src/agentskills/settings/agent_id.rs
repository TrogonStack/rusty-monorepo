use super::constants::AGENT_IDS;
use super::suggest::closest;

/// The id of an agent skills can be installed for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentId(&'static str);

impl AgentId {
    pub fn parse(text: &str) -> Option<Self> {
        AGENT_IDS.iter().find(|id| **id == text).map(|id| Self(id))
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    pub fn known() -> &'static [&'static str] {
        &AGENT_IDS
    }

    pub fn closest(wanted: &str) -> Vec<&'static str> {
        closest(wanted, &AGENT_IDS)
    }
}
