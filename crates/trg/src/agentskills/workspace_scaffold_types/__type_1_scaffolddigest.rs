#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaffoldDigest(pub(super) String);

impl ScaffoldDigest {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
