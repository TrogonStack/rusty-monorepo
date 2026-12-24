#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum CredentialPathError {
    #[error("server name is not usable as a secret path: {0}")]
    Path(#[from] PathError),

    #[error("server name `{name}` cannot address the `{kind}` backend: {reason}")]
    Name {
        name: String,
        kind: &'static str,
        reason: String,
    },
}
