#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why a [`RawSecretVar`] is not a valid address for the backend it names.
#[derive(Debug, thiserror::Error)]
pub enum SecretVarError {
    #[error("{site} names backend `{backend}`, which is not declared; declared: {declared}")]
    UnknownBackend {
        site: VarSite,
        backend: String,
        declared: String,
    },

    #[error("{site} names backend `{backend}`, but no secrets backends are declared; add a `[secrets.backends.{backend}]` section")]
    NoBackendsDeclared { site: VarSite, backend: String },

    /// The replacement is spelled out because there is deliberately no
    /// compatibility bridge between vocabularies, so the error has to be the
    /// instructions.
    #[error(
        "{site} names backend `{backend}` of kind `{kind}`, which is addressed with {}, not {}\n  {}",
        Vocabulary::of(*kind).spelled(site),
        given.spelled(site),
        Vocabulary::of(*kind).fix(site, backend)
    )]
    WrongVocabulary {
        site: VarSite,
        backend: String,
        kind: BackendKind,
        given: Vocabulary,
    },

    #[error("{site}: invalid `secret`: {cause}")]
    SecretId {
        site: VarSite,
        #[source]
        cause: GcpSecretIdError,
    },

    #[error("{site}: `fallbacks` must list at least one address")]
    EmptyFallbacks { site: VarSite },

    #[error("{site}: {cause}")]
    Reference {
        site: VarSite,
        #[source]
        cause: OpReferenceError,
    },

    #[error("{site}: invalid `path`: {cause}")]
    Path {
        site: VarSite,
        #[source]
        cause: PathError,
    },

    #[error("{site}: invalid `key`: {cause}")]
    Key {
        site: VarSite,
        #[source]
        cause: KeyError,
    },
}
