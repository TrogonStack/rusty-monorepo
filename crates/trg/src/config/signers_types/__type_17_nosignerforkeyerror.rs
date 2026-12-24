#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.message())]
pub struct NoSignerForKeyError {
    pub(super) declared: Vec<SignerName>,
}

impl NoSignerForKeyError {
    pub(super) fn message(&self) -> String {
        if self.declared.is_empty() {
            return "no signer is declared; add a `[git.ssh.signers.<name>]` section whose `public_key` is the key git is signing with".to_string();
        }
        let names: Vec<&str> = self.declared.iter().map(SignerName::as_str).collect();
        format!(
            "no declared signer has the public key git is signing with; declared signers: {}",
            names.join(", ")
        )
    }
}
