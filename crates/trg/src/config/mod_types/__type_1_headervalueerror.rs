#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum HeaderValueError {
    #[error("empty or whitespace-only values are not allowed")]
    Empty,
    #[error("{0}")]
    Invalid(#[source] http::header::InvalidHeaderValue),
}
