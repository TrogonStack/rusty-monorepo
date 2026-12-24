#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One signer with every address checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    pub(super) name: SignerName,
    pub(super) public_key: PublicKey,
    pub(super) primary: SignerAddress,
    pub(super) fallbacks: Vec<SignerAddress>,
}

impl Signer {
    pub fn name(&self) -> &SignerName {
        &self.name
    }

    pub fn public_key(&self) -> &PublicKey {
        &self.public_key
    }

    /// The addresses in the order they are tried.
    pub fn addresses(&self) -> impl Iterator<Item = &SignerAddress> {
        std::iter::once(&self.primary).chain(&self.fallbacks)
    }
}
