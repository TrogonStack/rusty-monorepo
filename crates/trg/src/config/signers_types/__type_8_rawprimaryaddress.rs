#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The first address, which alone may carry `fallbacks`.
///
/// Fallback entries are [`RawAddress`], which has no `fallbacks` field, so a
/// list nested inside a list is refused by the parser instead of by a check.
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct RawPrimaryAddress {
    pub(super) backend: Option<String>,
    pub(super) transit_key: Option<String>,
    pub(super) transit_mount: Option<String>,
    pub(super) ssh_agent: Option<String>,
    pub(super) fallbacks: Option<Vec<RawAddress>>,
}
