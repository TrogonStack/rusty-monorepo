#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Everything the backend needs.
///
/// Whatever ends up in a URL is checked by [`OpenBaoBackend::new`], so a value
/// that cannot address anything is refused while the config that spelled it is
/// still in view rather than at the first secret operation.
pub struct OpenBaoSettings {
    pub addr: String,
    pub mount: String,
    pub path_prefix: String,
    /// Whose credentials these are. A person is one owner across every
    /// machine they use, so this is stable in a config shared between them.
    pub owner: String,
    pub machine_id: Option<String>,
    pub token: TokenSource,
    pub ca_cert_file: Option<PathBuf>,
    pub timeout: Duration,
}
