#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A raw signature made for one public key, so its length is already known to
/// fit that key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature(pub(super) Vec<u8>);

impl Signature {
    pub fn new(key: &PublicKey, bytes: &[u8]) -> Result<Self, SignatureLengthError> {
        let expected = match key {
            PublicKey::Ed25519(_) => ED25519_SIGNATURE_LEN,
            PublicKey::Rsa(rsa) => rsa.modulus().len(),
        };
        if bytes.len() == expected {
            Ok(Self(bytes.to_vec()))
        } else {
            Err(SignatureLengthError {
                expected,
                got: bytes.len(),
            })
        }
    }
}
