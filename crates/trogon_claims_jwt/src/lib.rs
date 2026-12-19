#![doc = include_str!("../README.md")]

mod constants;
mod dpop;
mod keys;
#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use reqwest::redirect::Policy;
use reqwest::{Certificate, Client, Url};
use serde_json::value::RawValue;
use trogon_claims::ingest::jwt_payload_from_json;
use trogon_claims::{
    AuthenticationType, Binding, DynamicClaims, Identity, IngestProfile, NameClaimType, NumericDate, Principal,
    RoleClaimType, ValueObjectError,
};
use trogon_claims_middleware::{BearerToken, BearerVerifier, VerificationError};

use crate::constants::MAX_TOKEN_BYTES;
pub use crate::dpop::{DpopPrincipal, DpopVerifier};
use crate::keys::KeySource;

/// A single signature algorithm chosen by the service for its trusted issuer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SigningAlgorithm {
    /// ECDSA on P-256 with SHA-256.
    Es256,
    /// RSA PKCS#1 v1.5 with SHA-256.
    Rs256,
}

impl SigningAlgorithm {
    fn algorithm(self) -> Algorithm {
        match self {
            Self::Es256 => Algorithm::ES256,
            Self::Rs256 => Algorithm::RS256,
        }
    }
}

/// A configuration failure detected before serving any requests.
#[derive(Debug, thiserror::Error)]
pub enum ConfigurationError {
    /// Missing issuer or audience.
    #[error("issuer and audience must both be nonempty")]
    MissingTrust,
    /// The key source must be a fixed HTTPS URL.
    #[error("expected an HTTPS key source without credentials or fragment")]
    InvalidSource,
    /// The time budget and cache intervals must be positive and consistent.
    #[error("expected positive timeout and cache intervals with refresh interval at most the cache lifetime")]
    InvalidTiming,
    /// TLS or client setup failed.
    #[error("could not configure the HTTPS key client")]
    Client(#[from] reqwest::Error),
    /// The authentication label was rejected by the claims model.
    #[error("could not construct the claims profile")]
    Profile(#[from] ValueObjectError),
}

/// A bearer verifier for one issuer and audience. Share it through
/// [`BearerAuth`](trogon_claims_middleware::BearerAuth) to reuse the key cache.
pub struct JwksVerifier {
    keys: KeySource,
    validation: Validation,
    profile: IngestProfile,
}

/// Required trust settings for [`JwksVerifier::builder`].
/// Supply these from service configuration before accepting requests.
#[derive(Clone)]
pub struct JwksConfig<'a> {
    /// Exact value required in the token's `iss` claim.
    pub issuer: &'a str,
    /// Service identifier that must appear in the token's `aud` claim.
    pub audience: &'a str,
    /// Fixed HTTPS endpoint for the issuer's public signing keys.
    pub jwks_url: &'a str,
    /// The only signature algorithm this verifier accepts.
    pub signing_algorithm: SigningAlgorithm,
    /// Exact claim to use as the display name. The identity key stays `(iss, sub)`.
    pub name_claim_type: NameClaimType,
    /// Exact claim to use for role membership. No other claims contribute roles.
    pub role_claim_type: RoleClaimType,
}

struct KeyTiming {
    timeout: Duration,
    cache_ttl: Duration,
    refresh_interval: Duration,
}

/// Key transport and caching settings for [`JwksVerifier`].
#[must_use]
pub struct JwksVerifierBuilder {
    issuer: String,
    audience: String,
    url: String,
    algorithm: SigningAlgorithm,
    name_claim_type: NameClaimType,
    role_claim_type: RoleClaimType,
    root: Option<Vec<u8>>,
    timing: KeyTiming,
}

impl JwksVerifier {
    /// Start with named [`JwksConfig`] settings. The builder owns its copy.
    ///
    /// The builder rejects positional arguments because the issuer and key
    /// source URLs are easy to reverse.
    ///
    /// ```compile_fail
    /// use trogon_claims_jwt::{JwksVerifier, SigningAlgorithm};
    ///
    /// let _ = JwksVerifier::builder(
    ///     "https://issuer.example/keys", "documents", "https://issuer.example",
    ///     SigningAlgorithm::Es256,
    /// );
    /// ```
    pub fn builder(config: JwksConfig<'_>) -> JwksVerifierBuilder {
        JwksVerifierBuilder {
            issuer: config.issuer.to_owned(),
            audience: config.audience.to_owned(),
            url: config.jwks_url.to_owned(),
            algorithm: config.signing_algorithm,
            name_claim_type: config.name_claim_type,
            role_claim_type: config.role_claim_type,
            root: None,
            timing: KeyTiming {
                timeout: Duration::from_secs(2),
                cache_ttl: Duration::from_secs(300),
                refresh_interval: Duration::from_secs(30),
            },
        }
    }

    // Read only the routing metadata before signature verification. In
    // particular, no token field can choose the network destination.
    fn key_id(&self, compact: &str) -> Option<String> {
        if compact.len() > MAX_TOKEN_BYTES {
            return None;
        }
        let header = decode_header(compact).ok()?;
        let media_type = header.typ?;
        if header.alg != self.keys.algorithm()
            || !(media_type.eq_ignore_ascii_case("at+jwt") || media_type.eq_ignore_ascii_case("application/at+jwt"))
            || header.crit.is_some()
            || header.jku.is_some()
            || header.jwk.is_some()
            || header.x5u.is_some()
            || header.x5c.is_some()
            || header.enc.is_some()
            || header.zip.is_some()
            || header.extras.inner().contains_key("b64")
        {
            return None;
        }
        header.kid.filter(|id| !id.trim().is_empty())
    }

    fn principal(
        &self,
        compact: &str,
        key: &DecodingKey,
        clock: impl FnOnce() -> Option<NumericDate>,
    ) -> Option<Principal> {
        let ingested = self.signed_token(compact, key, clock)?;
        matches!(ingested.identity().binding(), Binding::Bearer).then(|| ingested.into_principal())
    }

    // Each caller must enforce its own sender constraint before returning a principal.
    // Keep the signed JSON intact so ingest sees duplicate members and exact numbers.
    fn signed_token(
        &self,
        compact: &str,
        key: &DecodingKey,
        clock: impl FnOnce() -> Option<NumericDate>,
    ) -> Option<trogon_claims::Ingested<DynamicClaims>> {
        let verified = decode::<Box<RawValue>>(compact, key, &self.validation).ok()?;
        let raw = jwt_payload_from_json(&verified.claims).ok()?;
        let ingested = Identity::<DynamicClaims>::ingest(&raw, &self.profile).ok()?;
        let claims = ingested.identity().claims().standard();
        let expires_at = claims.expires_at().ok()??;
        let not_before = claims.not_before().ok()?;
        let now = clock()?;
        if now >= expires_at || not_before.is_some_and(|start| now < start) {
            return None;
        }
        Some(ingested)
    }
}

impl JwksVerifierBuilder {
    /// Replace the default roots with a single DER-encoded trusted certificate.
    pub fn trusted_root_der(mut self, root: &[u8]) -> Self {
        self.root = Some(root.to_vec());
        self
    }

    /// Bound the total time waiting for a key, including concurrent refreshes.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timing.timeout = timeout;
        self
    }

    /// Set the maximum lifetime of a cached key set. Defaults to five minutes.
    pub fn cache_ttl(mut self, ttl: Duration) -> Self {
        self.timing.cache_ttl = ttl;
        self
    }

    /// Set the minimum delay between refresh attempts. Defaults to 30 seconds.
    /// The interval must be positive and at most the [cache lifetime](Self::cache_ttl).
    pub fn refresh_interval(mut self, interval: Duration) -> Self {
        self.timing.refresh_interval = interval;
        self
    }

    /// Validate settings and create the client. No keys are fetched at startup.
    pub fn build(self) -> Result<JwksVerifier, ConfigurationError> {
        if self.issuer.trim().is_empty() || self.audience.trim().is_empty() {
            return Err(ConfigurationError::MissingTrust);
        }
        let timing = self.timing;
        if timing.timeout.is_zero() || timing.refresh_interval.is_zero() || timing.refresh_interval > timing.cache_ttl {
            return Err(ConfigurationError::InvalidTiming);
        }
        let Ok(url) = Url::parse(&self.url) else {
            return Err(ConfigurationError::InvalidSource);
        };
        if url.scheme() != "https"
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err(ConfigurationError::InvalidSource);
        }
        let mut client = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .no_proxy()
            .timeout(timing.timeout);
        if let Some(root) = self.root {
            client = client.tls_certs_only([Certificate::from_der(&root)?]);
        }
        let algorithm = self.algorithm.algorithm();
        let keys = KeySource::new(client.build()?, url, algorithm, timing);
        let mut validation = Validation::new(algorithm);
        validation.set_issuer(&[self.issuer]);
        validation.set_audience(&[self.audience]);
        validation.set_required_spec_claims(&["iss", "sub", "aud", "exp"]);
        // jsonwebtoken rounds dates to whole seconds. Check both bounds in
        // signed_token using the signed payload's NumericDate values instead.
        validation.validate_exp = false;
        validation.validate_nbf = false;
        let profile = IngestProfile::new(
            AuthenticationType::try_new("jwt")?,
            self.name_claim_type,
            self.role_claim_type,
        );
        Ok(JwksVerifier {
            keys,
            validation,
            profile,
        })
    }
}

impl BearerVerifier for JwksVerifier {
    type Claims = DynamicClaims;

    async fn verify(&self, token: BearerToken<'_>) -> Result<Principal, VerificationError> {
        let compact = token.expose_for_verification();
        let id = self.key_id(compact).ok_or(VerificationError::Invalid)?;
        let key = self.keys.get(&id).await?;
        self.principal(compact, &key, now).ok_or(VerificationError::Invalid)
    }
}

fn now() -> Option<NumericDate> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    NumericDate::try_new(time.as_secs().try_into().ok()?, time.subsec_nanos()).ok()
}
