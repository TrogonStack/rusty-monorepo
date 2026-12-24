#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachePointer {
    pub report_dir: String,
    pub run_id: String,
    pub key_input: CacheKeyInput,
}
