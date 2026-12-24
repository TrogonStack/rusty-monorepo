#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("secret key must not be empty")]
    Empty,

    #[error("secret key `{0}` must not contain `#`")]
    Hash(String),
}
