use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::install_mode::InstallMode;
use super::source_type::SourceType;

/// One skill in the global `.skill-lock.json`, in the upstream CLI's spelling.
///
/// Fields a newer upstream release adds are kept in `other` and written back untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalLockEntry {
    pub source: String,
    pub source_type: SourceType,
    pub source_url: String,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_name: Option<String>,
    /// A GitHub tree SHA, a SHA-256 content hash, or empty when not yet recorded.
    #[serde(default)]
    pub skill_folder_hash: String,
    pub installed_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub well_known_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_mode: Option<InstallMode>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}
