#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a read reports about the version it returned.
///
/// Every field defaults, because nothing outside the fixtures reads any of
/// them: they are here to pin the wire shape. A response that omits one still
/// carries the credential in `data`, so refusing to parse it would lose a
/// secret over a field this crate never looks at.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VersionMetadata {
    pub version: u64,
    pub created_time: String,
    /// Empty until the version is soft-deleted.
    pub deletion_time: String,
    pub destroyed: bool,
    pub custom_metadata: Option<Value>,
}
