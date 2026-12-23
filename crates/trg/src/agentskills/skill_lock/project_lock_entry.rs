use serde::{Deserialize, Serialize};

use super::content_hash::ContentHash;
use super::hash_scope::HashScope;
use super::install_mode::InstallMode;
use super::source_type::SourceType;
use super::unverified_as_empty;

/// What `trg.lock` records about one installed skill.
///
/// Carries no timestamps or per-machine values, so lock files from parallel branches merge cleanly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectLockEntry {
    pub source: String,
    pub source_type: SourceType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    /// The name the source gave the skill, kept only when it was installed under another name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// Empty on disk when the content was never verified, for example after a version 1 migration.
    #[serde(with = "unverified_as_empty")]
    pub computed_hash: Option<ContentHash>,
    #[serde(default, skip_serializing_if = "HashScope::is_folder")]
    pub computed_hash_scope: HashScope,
    /// Eve subagent targets, where the empty string is the root agent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subagents: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eve_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub well_known_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_mode: Option<InstallMode>,
}
