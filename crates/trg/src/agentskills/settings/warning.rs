use super::agent_names::known_agents;
use std::fmt;
use std::path::PathBuf;

/// A mistake in a config file that is reported but does not stop the command:
/// the offending setting is skipped and the rest still applies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigWarning {
    UnknownKey {
        path: PathBuf,
        key: String,
        suggestions: Vec<String>,
    },
    LocalKeyIgnored {
        path: PathBuf,
        key: String,
    },
    InvalidValue {
        path: PathBuf,
        key: String,
        expected: String,
    },
    InvalidAgents {
        path: PathBuf,
        key: String,
        invalid: Vec<String>,
        suggestions: Vec<String>,
    },
}

impl ConfigWarning {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownKey { .. } => "SKILLS_CONFIG_UNKNOWN_KEY",
            Self::LocalKeyIgnored { .. } => "SKILLS_CONFIG_LOCAL_KEY_IGNORED",
            Self::InvalidValue { .. } => "SKILLS_CONFIG_INVALID_VALUE",
            Self::InvalidAgents { .. } => "SKILLS_CONFIG_INVALID_AGENTS",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::UnknownKey { path, key, .. } => {
                format!("Unknown key \"{key}\" in {} (ignored)", path.display())
            }
            Self::LocalKeyIgnored { path, key } => format!(
                "\"{key}\" can only be set in the global config; ignored in {}",
                path.display()
            ),
            Self::InvalidValue { path, key, expected } => format!(
                "Invalid value for \"{key}\" in {}: expected {expected} (ignored)",
                path.display()
            ),
            Self::InvalidAgents { path, key, invalid, .. } => format!(
                "Invalid agent ids in \"{key}\" in {}: {} (ignored)",
                path.display(),
                invalid.join(", ")
            ),
        }
    }

    pub fn fix(&self) -> Option<String> {
        match self {
            Self::UnknownKey { suggestions, .. } => Some(
                did_you_mean(suggestions)
                    .unwrap_or_else(|| format!("Valid keys: {}", super::key::ConfigKey::names().join(", "))),
            ),
            Self::LocalKeyIgnored { key, .. } => Some(format!("Run: trg ai skills config set -g {key} <value>")),
            Self::InvalidValue { .. } => None,
            Self::InvalidAgents { suggestions, .. } => {
                let valid = format!("Valid agents: {}", known_agents().join(", "));
                Some(match did_you_mean(suggestions) {
                    Some(hint) => format!("{hint} {valid}"),
                    None => valid,
                })
            }
        }
    }
}

fn did_you_mean(suggestions: &[String]) -> Option<String> {
    (!suggestions.is_empty()).then(|| format!("Did you mean {}?", suggestions.join(", ")))
}

impl fmt::Display for ConfigWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message())
    }
}
