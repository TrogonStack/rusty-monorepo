#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignerNameError {
    #[error("a signer name must not be empty")]
    Empty,

    #[error("signer name `{0}` may hold only ASCII letters, digits, `-` and `_`")]
    Characters(String),
}
