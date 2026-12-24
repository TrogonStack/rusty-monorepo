#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("secret path must not be empty")]
    Empty,

    #[error("secret path `{0}` must not start or end with `/`")]
    Slash(String),

    #[error("secret path `{0}` must not contain an empty segment")]
    EmptySegment(String),

    #[error("secret path `{0}` must not contain a `.` or `..` segment")]
    DotSegment(String),

    #[error("secret path `{0}` must not contain `#` (that separates a path from a key)")]
    Hash(String),
}
