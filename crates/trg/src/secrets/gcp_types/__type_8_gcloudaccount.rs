#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One row of `gcloud auth list`: an identity `gcloud` on this machine holds
/// credentials for.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct GcloudAccount {
    #[serde(default)]
    pub account: String,
}
