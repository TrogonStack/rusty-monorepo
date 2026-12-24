#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The payload of `GET <mount>/data/<path>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadPayload {
    /// `None` once the version is soft-deleted, which the server reports with
    /// a `404` rather than a `200`.
    pub data: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<VersionMetadata>,
}
