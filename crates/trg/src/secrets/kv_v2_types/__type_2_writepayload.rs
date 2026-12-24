#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The payload of `POST <mount>/data/<path>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WritePayload {
    pub version: u64,
    pub created_time: String,
    pub deletion_time: String,
    pub destroyed: bool,
    pub custom_metadata: Option<Value>,
}
