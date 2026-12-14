//! Verification of bearer access tokens using issuer public keys.

use std::time::Duration;

use trogon_claims::{DynamicClaims, Principal};
use trogon_claims_middleware::{BearerToken, BearerVerifier, VerificationError};

#[derive(Clone, Copy)]
pub enum SigningAlgorithm {
    Es256,
    Rs256,
}

#[derive(Debug, thiserror::Error)]
#[error("invalid verifier configuration")]
pub struct ConfigurationError;

pub struct JwksVerifier;
pub struct JwksVerifierBuilder;

impl JwksVerifier {
    pub fn builder(_: &str, _: &str, _: &str, _: SigningAlgorithm) -> JwksVerifierBuilder {
        JwksVerifierBuilder
    }
}

impl JwksVerifierBuilder {
    pub fn trusted_root_der(self, _: &[u8]) -> Self {
        self
    }
    pub fn timeout(self, _: Duration) -> Self {
        self
    }
    pub fn cache_policy(self, _: Duration, _: Duration) -> Self {
        self
    }
    pub fn build(self) -> Result<JwksVerifier, ConfigurationError> {
        Ok(JwksVerifier)
    }
}

impl BearerVerifier for JwksVerifier {
    type Claims = DynamicClaims;
    async fn verify(&self, _: BearerToken<'_>) -> Result<Principal, VerificationError> {
        Err(VerificationError::Invalid)
    }
}
