#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What `GET <mount>/keys/<name>` says about the version that signs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitPublicKey {
    pub key_type: String,
    pub public_key: String,
    /// Whether the key may be exported, which lets whoever may read the
    /// export path take the private half back out.
    pub exportable: bool,
    /// Whether the key may be backed up in the clear, with the same effect.
    pub allow_plaintext_backup: bool,
}
