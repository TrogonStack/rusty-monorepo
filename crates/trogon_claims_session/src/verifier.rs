use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rustls::pki_types::CertificateDer;
use rustls::{HandshakeKind, ServerConnection};
use sha2::{Digest, Sha256};
use trogon_claims::session::StoredPrincipal;
use trogon_claims::{DynamicClaims, MutualTls, PrimaryIdentityIndex, Principal, PrincipalKey, PrincipalKind};
use trogon_claims_middleware::{BearerToken, BearerVerifier, VerificationError};

use crate::{SessionError, SqliteSessions};

/// RFC 8705 x5t#S256 for a DER-encoded certificate. A digest alone is not proof.
pub fn certificate_thumbprint(cert: &CertificateDer<'_>) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(cert.as_ref()))
}

type Classifier = dyn Fn(&PrincipalKey) -> Result<PrincipalKind, VerificationError> + Send + Sync;

/// A verifier scoped to one authenticated TLS connection.
pub struct SessionVerifier {
    store: SqliteSessions,
    thumbprint: String,
    classify: Box<Classifier>,
}

impl SqliteSessions {
    /// Require a full handshake with mandatory client certificate validation.
    /// Configure rustls with trusted client roots and disable resumption.
    /// Do not share this verifier or its middleware across connections.
    pub fn for_connection(
        &self,
        peer: &ServerConnection,
        classify: impl Fn(&PrincipalKey) -> Result<PrincipalKind, VerificationError> + Send + Sync + 'static,
    ) -> Result<SessionVerifier, SessionError> {
        if peer.is_handshaking()
            || !matches!(
                peer.handshake_kind(),
                Some(HandshakeKind::Full | HandshakeKind::FullWithHelloRetryRequest)
            )
        {
            return Err(SessionError::Invalid);
        }
        let leaf = peer
            .peer_certificates()
            .and_then(|certs| certs.first())
            .ok_or(SessionError::Invalid)?;
        Ok(SessionVerifier {
            store: self.clone(),
            thumbprint: certificate_thumbprint(leaf),
            classify: Box::new(classify),
        })
    }
}

impl SessionVerifier {
    /// Supply this connection's proof to the corresponding request extensions.
    pub fn thumbprint(&self) -> &str {
        &self.thumbprint
    }

    fn restore(&self, snapshot: &[u8]) -> Result<Principal, VerificationError> {
        let Ok(stored) = serde_json::from_slice::<StoredPrincipal>(snapshot) else {
            return Err(VerificationError::Unavailable);
        };
        let principal = stored.into_trusted_principal();
        let primary = principal
            .primary()
            .as_authenticated()
            .ok_or(VerificationError::Invalid)?;
        let Ok(proof) = primary.verify_binding::<MutualTls>(&self.thumbprint) else {
            return Err(VerificationError::Invalid);
        };
        let kind = (self.classify)(primary.key())?;
        let mut identities = principal.identities().to_vec();
        let index = identities
            .iter()
            .position(|id| {
                id.as_authenticated()
                    .is_some_and(|identity| std::ptr::eq(identity, primary))
            })
            .ok_or(VerificationError::Invalid)?;
        let Ok(classified) = principal.primary().clone().try_with_kind(kind) else {
            return Err(VerificationError::Invalid);
        };
        let Ok(bound) = classified.try_with_verified_binding(proof) else {
            return Err(VerificationError::Invalid);
        };
        identities[index] = bound;
        let mut iter = identities.into_iter();
        let first = iter.next().ok_or(VerificationError::Invalid)?;
        let restored = iter.fold(Principal::new(first), Principal::with_identity);
        // The snapshot already selected this authenticated identity. A failed
        // reconstruction is a store inconsistency, not a credential rejection.
        match restored.try_with_primary(PrimaryIdentityIndex::new(index)) {
            Ok(principal) => Ok(principal),
            Err(_) => Err(VerificationError::Unavailable),
        }
    }
}

impl BearerVerifier for SessionVerifier {
    type Claims = DynamicClaims;

    async fn verify(&self, token: BearerToken<'_>) -> Result<Principal, VerificationError> {
        let handle = token.expose_for_verification();
        if handle.len() != 43 {
            return Err(VerificationError::Invalid);
        }
        match self.store.lookup(handle).await {
            Ok(Some(snapshot)) => self.restore(&snapshot),
            Ok(None) => Err(VerificationError::Invalid),
            Err(_) => Err(VerificationError::Unavailable),
        }
    }
}
