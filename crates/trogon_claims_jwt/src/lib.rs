#![doc = include_str!("../README.md")]

mod constants;
mod keys;

use std::time::Duration;

use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use reqwest::redirect::Policy;
use reqwest::{Certificate, Client, Url};
use serde_json::value::RawValue;
use trogon_claims::ingest::jwt_payload_from_json;
use trogon_claims::{
    AuthenticationType, Binding, DynamicClaims, Identity, IngestProfile, NameClaimType, Principal, RoleClaimType,
    ValueObjectError, WellKnownClaim,
};
use trogon_claims_middleware::{BearerToken, BearerVerifier, VerificationError};

use crate::constants::MAX_TOKEN_BYTES;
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

/// Key transport and caching settings for [`JwksVerifier`].
#[must_use]
pub struct JwksVerifierBuilder {
    issuer: String,
    audience: String,
    url: String,
    algorithm: SigningAlgorithm,
    root: Option<Vec<u8>>,
    timeout: Duration,
    ttl: Duration,
    refresh_interval: Duration,
}

impl JwksVerifier {
    /// Start with the exact issuer, service audience and HTTPS JWKS endpoint
    /// supplied by the application at startup.
    ///
    /// Positional strings can silently swap the issuer and key source.
    ///
    /// ```compile_fail
    /// use trogon_claims_jwt::{JwksVerifier, SigningAlgorithm};
    ///
    /// let _ = JwksVerifier::builder(
    ///     "https://issuer.example/keys", "documents", "https://issuer.example",
    ///     SigningAlgorithm::Es256,
    /// );
    /// ```
    pub fn builder(issuer: &str, audience: &str, jwks_url: &str, algorithm: SigningAlgorithm) -> JwksVerifierBuilder {
        JwksVerifierBuilder {
            issuer: issuer.to_owned(),
            audience: audience.to_owned(),
            url: jwks_url.to_owned(),
            algorithm,
            root: None,
            timeout: Duration::from_secs(2),
            ttl: Duration::from_secs(300),
            refresh_interval: Duration::from_secs(30),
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

    // Keep all token parser diagnostics private. Preserve the signed JSON,
    // including duplicate fields, through the claims ingest boundary.
    fn principal(&self, compact: &str, key: &DecodingKey) -> Option<Principal> {
        let verified = decode::<Box<RawValue>>(compact, key, &self.validation).ok()?;
        let raw = jwt_payload_from_json(&verified.claims).ok()?;
        let ingested = Identity::<DynamicClaims>::ingest(&raw, &self.profile).ok()?;
        matches!(ingested.identity().binding(), Binding::Bearer).then(|| ingested.into_principal())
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
        self.timeout = timeout;
        self
    }

    /// Set the maximum lifetime of a cached set and minimum time between
    /// refresh attempts. Neither interval may be zero.
    pub fn cache_policy(mut self, ttl: Duration, refresh_interval: Duration) -> Self {
        self.ttl = ttl;
        self.refresh_interval = refresh_interval;
        self
    }

    /// Validate settings and create the client. No keys are fetched at startup.
    pub fn build(self) -> Result<JwksVerifier, ConfigurationError> {
        if self.issuer.trim().is_empty() || self.audience.trim().is_empty() {
            return Err(ConfigurationError::MissingTrust);
        }
        if self.timeout.is_zero() || self.refresh_interval.is_zero() || self.refresh_interval > self.ttl {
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
            .timeout(self.timeout);
        if let Some(root) = self.root {
            client = client.tls_certs_only([Certificate::from_der(&root)?]);
        }
        let algorithm = self.algorithm.algorithm();
        let keys = KeySource::new(
            client.build()?,
            url,
            algorithm,
            self.timeout,
            self.ttl,
            self.refresh_interval,
        );
        let mut validation = Validation::new(algorithm);
        validation.set_issuer(&[self.issuer]);
        validation.set_audience(&[self.audience]);
        validation.set_required_spec_claims(&["iss", "sub", "aud", "exp"]);
        validation.validate_nbf = true;
        validation.leeway = 0;
        // The library uses a strict less-than comparison at second precision.
        validation.reject_tokens_expiring_in_less_than = 1;
        let profile = IngestProfile::new(
            AuthenticationType::try_new("jwt")?,
            NameClaimType::new(WellKnownClaim::Sub.into()),
            RoleClaimType::new(WellKnownClaim::Roles.into()),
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
        self.principal(compact, &key).ok_or(VerificationError::Invalid)
    }
}
