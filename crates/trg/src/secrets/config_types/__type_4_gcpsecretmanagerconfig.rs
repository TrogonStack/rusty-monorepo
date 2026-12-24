#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct GcpSecretManagerConfig {
    /// The project whose secrets this backend reads and writes.
    ///
    /// Required, because `gcloud`'s own default is machine-local state rather
    /// than something this config says. See the module docs on
    /// [`super::super::gcp`].
    pub project: GcpProject,
    /// The `gcloud` identity to act as.
    ///
    /// Required, because `gcloud`'s active account is machine-local state as
    /// much as its default project is.
    pub account: GcpAccount,
}
