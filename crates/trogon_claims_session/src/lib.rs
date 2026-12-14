use std::path::Path;
use std::time::SystemTime;

use trogon_claims::Principal;

pub struct SqliteSessions;
pub struct SessionToken;

impl SessionToken {
    pub fn expose_for_authorization(&self) -> &str {
        ""
    }
}

#[derive(Debug)]
pub enum SessionError {
    Invalid,
    Expired,
}

impl SqliteSessions {
    pub async fn open(_path: impl AsRef<Path>) -> Result<Self, SessionError> {
        Ok(Self)
    }
    pub async fn open_with_clock(
        _path: impl AsRef<Path>,
        _clock: impl Fn() -> SystemTime + Send + Sync + 'static,
    ) -> Result<Self, SessionError> {
        Ok(Self)
    }
    pub async fn issue(&self, _principal: &Principal, _expires_at: SystemTime) -> Result<SessionToken, SessionError> {
        Err(SessionError::Invalid)
    }
    pub async fn revoke(&self, _token: &SessionToken) -> Result<bool, SessionError> {
        Ok(false)
    }
    pub async fn purge_expired(&self) -> Result<usize, SessionError> {
        Ok(0)
    }
}

use rustls::pki_types::CertificateDer;
use rustls::ServerConnection;
use trogon_claims::{DynamicClaims, PrincipalKey, PrincipalKind};
use trogon_claims_middleware::{BearerToken, BearerVerifier, VerificationError};

pub fn certificate_thumbprint(_cert: &CertificateDer<'_>) -> String {
    String::new()
}

pub struct SessionVerifier;

impl SqliteSessions {
    pub fn for_connection(
        &self,
        _peer: &ServerConnection,
        _classify: impl Fn(&PrincipalKey) -> Result<PrincipalKind, VerificationError> + Send + Sync + 'static,
    ) -> Result<SessionVerifier, SessionError> {
        Ok(SessionVerifier)
    }
}

impl SessionVerifier {
    pub fn thumbprint(&self) -> &str {
        ""
    }
}

impl BearerVerifier for SessionVerifier {
    type Claims = DynamicClaims;

    async fn verify(&self, _token: BearerToken<'_>) -> Result<Principal, VerificationError> {
        Err(VerificationError::Invalid)
    }
}
