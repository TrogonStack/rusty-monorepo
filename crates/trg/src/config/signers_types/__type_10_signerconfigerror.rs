#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignerConfigError {
    #[error("`[git.ssh.signers.{signer}]`: `{backend}` is not a declared secrets backend; declared: {declared}")]
    UndeclaredBackend {
        signer: SignerName,
        backend: String,
        declared: String,
    },

    #[error(
        "`[git.ssh.signers.{signer}]`: backend `{backend}` is of kind `{kind}`, but a Transit key needs an `openbao` backend"
    )]
    NotOpenbao {
        signer: SignerName,
        backend: String,
        kind: BackendKind,
    },

    #[error("`[git.ssh.signers.{signer}]`: an address must be either `{{ backend, transit_key }}` or `{{ ssh_agent }}`: {problem}")]
    Address { signer: SignerName, problem: String },

    #[error("`[git.ssh.signers.{signer}]`: `fallbacks` is empty; list an address or remove it")]
    EmptyFallbacks { signer: SignerName },

    #[error("`[git.ssh.signers.{signer}]`: `{field}` must be one or more segments of [A-Za-z0-9._-] joined by `/`, got `{value}`")]
    Segment {
        signer: SignerName,
        field: &'static str,
        value: String,
    },

    #[error("`[git.ssh.signers.{second}]` repeats the public key of `[git.ssh.signers.{first}]`; a key identifies exactly one signer")]
    DuplicateKey { first: SignerName, second: SignerName },
}
