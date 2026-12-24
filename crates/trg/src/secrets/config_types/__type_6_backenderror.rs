#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("`{name}` is not a declared secrets backend; declared: {declared}")]
    Unknown { name: String, declared: String },

    #[error("`{name}` is not a declared secrets backend; add a `[secrets.backends.{name}]` section")]
    NoneDeclared { name: String },

    #[error("`[secrets.backends.{name}]`: declare exactly one of `token_file` or `token`, not {found}")]
    TokenSource { name: String, found: &'static str },

    #[error("`[secrets.backends.{name}]`: `{field}` could not be resolved: {cause}")]
    Resolve {
        name: String,
        field: &'static str,
        #[source]
        cause: Box<VarResolveError>,
    },

    /// A backend reaching a backend to learn how to reach a backend.
    ///
    /// `addr` and `token` are what a read needs before it can happen, so a
    /// `{ backend = ... }` there would have to be resolved by the very backend
    /// it is describing. Refused while the config is being read, rather than
    /// left to fail as a cycle at the first use.
    #[error("`[secrets.backends.{name}]`: `{field}` cannot come from a secrets backend, because it is what reaching one requires")]
    SecretVar { name: String, field: &'static str },

    #[error("`[secrets.backends.{name}]`: {cause}")]
    Build {
        name: String,
        #[source]
        cause: OpenBaoBuildError,
    },
}

impl BackendError {
    /// Whether a backend that could not be built may be skipped by an opted-in
    /// fallback list.
    ///
    /// A failure qualifies when it is a property of the machine: a field that
    /// failed to resolve, such as `{ env = "BAO_ADDR" }` on a machine that does
    /// not set it, or a `ca_cert_file` this host cannot open. The next address
    /// is what the list is for. Every other variant is the config being wrong,
    /// and is wrong on every machine, so skipping it would hide a mistake
    /// behind a working fallback.
    pub fn allows_fallback(&self) -> bool {
        match self {
            Self::Resolve { .. } => true,
            Self::Unknown { .. } | Self::NoneDeclared { .. } | Self::TokenSource { .. } | Self::SecretVar { .. } => {
                false
            }
            Self::Build { cause, .. } => cause.is_machine_local(),
        }
    }
}
