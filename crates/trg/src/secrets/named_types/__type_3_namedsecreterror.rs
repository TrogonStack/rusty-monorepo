#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why a name did not lead to a read.
#[derive(Debug, thiserror::Error)]
pub enum NamedSecretError {
    #[error("no secret named `{name}` is declared; declared: {declared}")]
    Unknown { name: SecretName, declared: String },

    #[error("no secret named `{name}` is declared; add a `[secrets.vars.{name}]` section")]
    NoneDeclared { name: SecretName },

    #[error("{0}")]
    Var(#[from] SecretVarError),
}
