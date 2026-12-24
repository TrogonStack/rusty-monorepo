#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GcpSecretIdError {
    #[error("Secret Manager secret id must not be empty")]
    Empty,

    #[error("Secret Manager secret id `{0}` is longer than {SECRET_ID_MAX_LEN} characters")]
    TooLong(String),

    #[error("Secret Manager secret id `{0}` may hold only ASCII letters, digits, `-` and `_`")]
    Characters(String),

    /// Legal to Secret Manager, refused here because the id is handed to
    /// `gcloud` as a positional argument, where a leading `-` reads as a flag.
    #[error("Secret Manager secret id `{0}` must not start with `-`")]
    Dash(String),
}
