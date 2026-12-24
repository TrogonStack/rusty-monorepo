#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An RSA public key as big-endian integers without leading zeros, so the same
/// key reads the same however it was encoded.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RsaPublicKey {
    pub(super) exponent: Vec<u8>,
    pub(super) modulus: Vec<u8>,
}

impl RsaPublicKey {
    pub fn new(exponent: &[u8], modulus: &[u8]) -> Result<Self, PublicKeyError> {
        let exponent = strip_leading_zeros(exponent);
        let modulus = strip_leading_zeros(modulus);
        if exponent.is_empty() {
            return Err(PublicKeyError::Blob("empty RSA exponent"));
        }
        if !(RSA_MIN_MODULUS_BYTES..=RSA_MAX_MODULUS_BYTES).contains(&modulus.len()) {
            return Err(PublicKeyError::Blob("RSA keys must be between 2048 and 8192 bits"));
        }
        Ok(Self {
            exponent: exponent.to_vec(),
            modulus: modulus.to_vec(),
        })
    }

    pub fn exponent(&self) -> &[u8] {
        &self.exponent
    }

    pub fn modulus(&self) -> &[u8] {
        &self.modulus
    }
}
