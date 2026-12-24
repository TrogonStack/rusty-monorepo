#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The declared signers, which no two of share a key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signers(pub(super) Vec<Signer>);

impl Signers {
    /// The signer whose key this is. There is no default: signing with
    /// something other than the key git asked for would produce a signature
    /// that verifies as someone else.
    pub fn select(&self, key: &PublicKey) -> Result<&Signer, NoSignerForKeyError> {
        self.0
            .iter()
            .find(|signer| &signer.public_key == key)
            .ok_or_else(|| NoSignerForKeyError {
                declared: self.0.iter().map(|s| s.name.clone()).collect(),
            })
    }

    pub fn iter(&self) -> impl Iterator<Item = &Signer> {
        self.0.iter()
    }
}
