#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum RefError {
    #[error("secret reference `{0}` must be `<path>#<key>`")]
    Shape(String),

    #[error("secret reference `{reference}`: {cause}")]
    Path { reference: String, cause: PathError },

    #[error("secret reference `{reference}`: {cause}")]
    Key { reference: String, cause: KeyError },
}
