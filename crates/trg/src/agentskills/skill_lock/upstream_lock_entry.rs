use serde::Deserialize;

use super::hash_scope::HashScope;
use super::install_mode::InstallMode;

/// One entry of the upstream CLI's `skills-lock.json`, in its camelCase spelling.
/// Fields this tool has no use for are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpstreamLockEntry {
    pub source: String,
    pub source_type: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default, rename = "ref")]
    pub git_ref: Option<String>,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub skill_path: Option<String>,
    #[serde(default)]
    pub skill_name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub via: Option<String>,
    pub computed_hash: String,
    #[serde(default)]
    pub computed_hash_scope: Option<HashScope>,
    #[serde(default)]
    pub subagents: Option<Vec<String>>,
    #[serde(default)]
    pub eve_hash: Option<String>,
    #[serde(default)]
    pub well_known_digest: Option<String>,
    #[serde(default)]
    pub install_mode: Option<InstallMode>,
}
