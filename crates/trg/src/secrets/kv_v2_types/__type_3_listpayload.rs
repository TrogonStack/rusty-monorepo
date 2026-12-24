#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The payload of `LIST <mount>/metadata/<path>`. A key naming a folder rather
/// than a secret ends in `/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListPayload {
    pub keys: Vec<String>,
}
