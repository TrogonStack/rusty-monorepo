use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Whether a skill is installed for one project or for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Project,
    Global,
}

/// Reads a scope another tool wrote, treating one this tool does not know as unset.
pub(super) fn lenient<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Scope>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(Scope::deserialize(value).ok())
}
