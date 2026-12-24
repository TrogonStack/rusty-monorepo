#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GcpAccountError {
    #[error("Google Cloud account must not be empty")]
    Empty,

    /// `gcloud` would read this as a flag rather than as the account to use.
    #[error("Google Cloud account `{0}` must not start with `-`")]
    Dash(String),
}
