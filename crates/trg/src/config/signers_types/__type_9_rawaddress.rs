#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct RawAddress {
    pub(super) backend: Option<String>,
    pub(super) transit_key: Option<String>,
    pub(super) transit_mount: Option<String>,
    pub(super) ssh_agent: Option<String>,
}
