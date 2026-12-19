mod proof;
mod replay;

use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

use http::header::AUTHORIZATION;
use http::{HeaderMap, HeaderName, Method, Uri};
use trogon_claims::{AuthenticatedPrincipal, Binding, Dpop, DynamicClaims, Refined, WithBinding};
use trogon_claims_middleware::VerificationError::{self, Invalid, Unavailable};

use self::proof::Proof;
use self::replay::ReplayWindow;
use crate::constants::MAX_TOKEN_BYTES;
use crate::{now, JwksVerifier};

/// A caller bound to the key that signed this request's DPoP proof.
pub type DpopPrincipal = AuthenticatedPrincipal<DynamicClaims, WithBinding<Refined, Dpop>>;

#[doc = include_str!("../DPOP.md")]
pub struct DpopVerifier {
    issuer: JwksVerifier,
    replay: Mutex<ReplayWindow>,
}

impl DpopVerifier {
    /// Share one instance across all requests in the replay protection domain.
    /// Size the cache for peak accepted proofs per minute.
    pub fn new(issuer: JwksVerifier, replay_capacity: NonZeroUsize) -> Self {
        Self {
            issuer,
            replay: Mutex::new(ReplayWindow::new(replay_capacity)),
        }
    }

    /// Verify the access token and the request proof, then reserve the proof ID once.
    /// Supply the actual method and the public HTTPS URI from trusted routing data.
    pub async fn verify(
        &self,
        method: &Method,
        target: &Uri,
        headers: &HeaderMap,
    ) -> Result<DpopPrincipal, VerificationError> {
        let (scheme, value) = one(headers, AUTHORIZATION)
            .and_then(|header| header.split_once(' '))
            .ok_or(Invalid)?;
        if !scheme.eq_ignore_ascii_case("DPoP") {
            return Err(Invalid);
        }
        let token = value.trim_start_matches(' ');
        let compact = one(headers, HeaderName::from_static("dpop")).ok_or(Invalid)?;
        let id = self.issuer.key_id(token).ok_or(Invalid)?;
        let (proof, thumbprint) = Proof::verify(compact, method, target, token).ok_or(Invalid)?;
        let key = self.issuer.keys.get(&id).await?;
        let ingested = self.issuer.signed_token(token, &key, now).ok_or(Invalid)?;
        let Binding::Asserted(cnf) = ingested.identity().binding() else {
            return Err(Invalid);
        };
        if cnf.jwk().is_some()
            || cnf.jku().is_some()
            || cnf.kid().is_some()
            || cnf.has_jwe()
            || cnf.x5t_s256().is_some()
            || !cnf.other_members().is_empty()
        {
            return Err(Invalid);
        }
        let principal = AuthenticatedPrincipal::try_new(Arc::new(ingested.into_principal()))
            .ok()
            .and_then(|caller| caller.try_bind::<Dpop>(&thumbprint).ok())
            .ok_or(Invalid)?;
        let Ok(mut replay) = self.replay.lock() else {
            return Err(Unavailable);
        };
        replay.admit(&thumbprint, &proof.jti, proof.iat, now().ok_or(Unavailable)?.secs())?;
        Ok(principal)
    }
}

fn one(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    if values.next().is_some() || value.len() > MAX_TOKEN_BYTES {
        return None;
    }
    value.to_str().ok()
}
