use super::agent_names::known_agents;
use super::key::ConfigKey;

/// A `config set` or `config get` request that names no usable setting or value.
#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("Unknown config key: {key}")]
    UnknownKey { key: String, suggestions: Vec<String> },
    #[error("{key} can only be set in global config")]
    GlobalOnly { key: String },
    #[error("{key} requires a value")]
    RequiresValue { key: String },
    #[error("{message}")]
    InvalidValue { message: String },
    #[error("Invalid agents: {}", invalid.join(", "))]
    InvalidAgents {
        invalid: Vec<String>,
        suggestions: Vec<String>,
    },
}

impl EditError {
    pub fn fix(&self) -> Option<String> {
        match self {
            Self::UnknownKey { suggestions, .. } => {
                let valid = format!("Valid keys: {}", ConfigKey::names().join(", "));
                Some(match did_you_mean(suggestions) {
                    Some(hint) => format!("{hint} {valid}"),
                    None => valid,
                })
            }
            Self::GlobalOnly { key } => Some(format!(
                "Run with --global (-g): trg ai skills config set -g {key} <value>"
            )),
            Self::InvalidAgents { suggestions, .. } => {
                let valid = format!("Valid agents: {}", known_agents().join(", "));
                Some(match did_you_mean(suggestions) {
                    Some(hint) => format!("{hint} {valid}"),
                    None => valid,
                })
            }
            Self::RequiresValue { .. } | Self::InvalidValue { .. } => None,
        }
    }
}

fn did_you_mean(suggestions: &[String]) -> Option<String> {
    (!suggestions.is_empty()).then(|| format!("Did you mean {}?", suggestions.join(", ")))
}
