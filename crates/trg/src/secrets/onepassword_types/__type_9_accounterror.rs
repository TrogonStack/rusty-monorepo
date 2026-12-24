#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error("1Password account must not be empty")]
    Empty,

    /// `op` would read this as a flag rather than as the account to use, and
    /// report something about an unknown option instead of about the config.
    #[error("1Password account `{0}` must not start with `-`")]
    Dash(String),
}
