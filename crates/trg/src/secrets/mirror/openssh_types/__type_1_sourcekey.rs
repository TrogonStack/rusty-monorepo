#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A private key ready to import, with the public half it was checked against.
pub struct SourceKey {
    pub(super) public: PublicKey,
    pub(super) transit_type: &'static str,
    pub(super) pkcs8: SecretSlice<u8>,
}

impl SourceKey {
    pub fn public(&self) -> &PublicKey {
        &self.public
    }

    /// The `type` Transit names this key by.
    pub fn transit_type(&self) -> &'static str {
        self.transit_type
    }

    /// The PKCS#8 document, which is what gets wrapped.
    pub fn pkcs8(&self) -> &[u8] {
        self.pkcs8.expose_secret()
    }
}

impl std::fmt::Debug for SourceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SourceKey({}, {})", self.transit_type, self.public.type_name())
    }
}
