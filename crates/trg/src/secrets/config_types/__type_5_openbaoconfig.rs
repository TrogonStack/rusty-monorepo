#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct OpenbaoConfig {
    pub addr: RawVarSource,
    pub mount: String,
    pub path_prefix: String,
    /// Required, unlike every other segment field.
    ///
    /// A shared instance is the reason to reach for this backend at all, and
    /// on one the subtree a credential lands in is the ACL boundary. Letting
    /// it default means the first person to log in quietly takes `trg/mcp/*`
    /// for everyone, and the second silently rotates their refresh token. That
    /// is not a failure anyone sees until a provider treats the reuse as replay
    /// and revokes the grant, so it is refused while the config is still in
    /// view instead.
    pub owner: String,
    #[serde(default)]
    pub machine_id: Option<String>,
    #[serde(default)]
    pub token_file: Option<String>,
    #[serde(default)]
    pub token: Option<RawVarSource>,
    #[serde(default)]
    pub ca_cert_file: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}
