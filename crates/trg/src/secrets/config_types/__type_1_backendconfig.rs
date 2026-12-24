#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `[secrets.backends.<name>]` entry.
///
/// `kind` is a closed enum, so an unrecognised value fails at parse time with
/// serde naming the kinds that do exist.
#[derive(Debug, Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BackendConfig {
    Keychain(KeychainConfig),
    Openbao(Box<OpenbaoConfig>),
    /// Renamed because the product is spelled `1Password`, so the Rust
    /// identifier follows it; the `kind = "onepassword"` a config file writes
    /// is unchanged.
    #[serde(rename = "onepassword")]
    OnePassword(OnePasswordConfig),
    /// Google Cloud Secret Manager, spelled `kind = "gcp_secret_manager"`.
    GcpSecretManager(GcpSecretManagerConfig),
}

impl BackendConfig {
    pub fn kind(&self) -> BackendKind {
        match self {
            Self::Keychain(_) => BackendKind::Keychain,
            Self::Openbao(_) => BackendKind::Openbao,
            Self::OnePassword(_) => BackendKind::OnePassword,
            Self::GcpSecretManager(_) => BackendKind::GcpSecretManager,
        }
    }
}
