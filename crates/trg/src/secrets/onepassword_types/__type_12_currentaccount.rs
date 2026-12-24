#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// `op account get` — what the addressed account looks like to a live session.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CurrentAccount {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub state: String,
}
