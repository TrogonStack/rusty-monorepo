#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why a table is not shaped like any of the three address vocabularies.
///
/// Raised while the file is parsed, because none of it depends on which
/// backend the table names.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddressShapeError {
    #[error("backend `{backend}`: `{present}` needs `{missing}` as well; `{missing}` is missing")]
    Incomplete {
        backend: String,
        present: &'static str,
        missing: &'static str,
    },

    #[error(
        "backend `{backend}`: no address; give `path` and `key` (keychain, openbao), `ref` (onepassword) or `secret` (gcp_secret_manager)"
    )]
    Empty { backend: String },

    #[error(
        "backend `{backend}`: {given} mix address spellings; use exactly one of `path` and `key`, `ref`, or `secret`"
    )]
    Mixed { backend: String, given: String },
}
