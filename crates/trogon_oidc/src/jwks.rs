use std::sync::Arc;

use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, Jwk, JwkSet, KeyAlgorithm, KeyOperations, PublicKeyUse};
use jsonwebtoken::Algorithm;
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::{Mutex, RwLock};
use tokio::time::Instant;

use crate::constants::{JWKS_CACHE_TTL, JWKS_REFRESH_INTERVAL, MAX_JWKS_BYTES};
use crate::{bounded_body, successful_response, OidcError};

/// One fetched key set, with the provider's document kept verbatim.
pub(crate) struct JwksSnapshot {
    requested_at: Instant,
    /// Fetched because an earlier set could not verify a token.
    on_demand: bool,
    document: Value,
    set: JwkSet,
}

impl JwksSnapshot {
    pub(crate) fn document(&self) -> &Value {
        &self.document
    }

    pub(crate) fn set(&self) -> &JwkSet {
        &self.set
    }
}

/// The provider's key set, fetched by one caller at a time and shared by all.
pub(crate) struct JwksSource {
    http: Client,
    uri: String,
    cache: RwLock<Option<Arc<JwksSnapshot>>>,
    /// When the last request that has not succeeded was made.
    last_unsuccessful: Mutex<Option<Instant>>,
}

impl JwksSource {
    pub(crate) fn new(http: Client, uri: String) -> Self {
        Self {
            http,
            uri,
            cache: RwLock::default(),
            last_unsuccessful: Mutex::default(),
        }
    }

    /// Return the cached key set, fetching it when it is missing or expired.
    pub(crate) async fn current(&self) -> Result<Arc<JwksSnapshot>, OidcError> {
        if let Some(cached) = self.cached().await {
            return Ok(cached);
        }
        self.refresh(None).await
    }

    /// Return a key set newer than `seen`, or `seen` itself when it already came
    /// from such a request within the refresh interval.
    ///
    /// A regular fetch does not start the interval, so a rotation right after it
    /// does not fail the login that first uses the new key.
    pub(crate) async fn newer_than(&self, seen: &Arc<JwksSnapshot>) -> Result<Arc<JwksSnapshot>, OidcError> {
        self.refresh(Some(seen)).await
    }

    async fn cached(&self) -> Option<Arc<JwksSnapshot>> {
        let cache = self.cache.read().await;
        cache
            .as_ref()
            .filter(|snapshot| snapshot.requested_at.elapsed() < JWKS_CACHE_TTL)
            .cloned()
    }

    async fn refresh(&self, seen: Option<&Arc<JwksSnapshot>>) -> Result<Arc<JwksSnapshot>, OidcError> {
        // Holding the lock across the request coalesces concurrent misses and
        // keeps an older response from replacing a newer key set.
        let mut last_unsuccessful = self.last_unsuccessful.lock().await;
        if let Some(cached) = self.cached().await {
            let already_refreshed = seen.is_none_or(|seen| !Arc::ptr_eq(seen, &cached));
            if already_refreshed || (cached.on_demand && cached.requested_at.elapsed() < JWKS_REFRESH_INTERVAL) {
                return Ok(cached);
            }
        }
        if last_unsuccessful.is_some_and(|failed| failed.elapsed() < JWKS_REFRESH_INTERVAL) {
            return Err(OidcError::JwksUnavailable);
        }
        // Count an on-demand request even if its caller stops waiting for it. A
        // regular fetch is not counted, so one abandoned login cannot block others.
        if seen.is_some() {
            *last_unsuccessful = Some(Instant::now());
        }
        match self.fetch(seen.is_some()).await {
            Ok(snapshot) => {
                let snapshot = Arc::new(snapshot);
                *self.cache.write().await = Some(Arc::clone(&snapshot));
                *last_unsuccessful = None;
                Ok(snapshot)
            }
            Err(error) => {
                *last_unsuccessful = Some(Instant::now());
                Err(error)
            }
        }
    }

    async fn fetch(&self, on_demand: bool) -> Result<JwksSnapshot, OidcError> {
        let requested_at = Instant::now();
        let response = self.http.get(&self.uri).send().await.map_err(OidcError::Http)?;
        let response = successful_response(response)?;
        let bytes = bounded_body(response, MAX_JWKS_BYTES).await?;
        let document: Value = serde_json::from_slice(&bytes).map_err(OidcError::Jwks)?;
        let set = JwkSet::deserialize(&document).map_err(OidcError::Jwks)?;
        Ok(JwksSnapshot {
            requested_at,
            on_demand,
            document,
            set,
        })
    }
}

/// Select the key that must verify a token signed with `algorithm`.
///
/// A token without a key ID is only accepted when a single key could have
/// signed it.
pub(crate) fn signing_key<'a>(
    set: &'a JwkSet,
    key_id: Option<&str>,
    algorithm: Algorithm,
) -> Result<&'a Jwk, OidcError> {
    let Some(key_id) = key_id else {
        let mut candidates = set.keys.iter().filter(|jwk| eligible(jwk, algorithm));
        return match (candidates.next(), candidates.next()) {
            (Some(jwk), None) => Ok(jwk),
            _ => Err(OidcError::MissingKeyId),
        };
    };
    let mut matches = set
        .keys
        .iter()
        .filter(|jwk| jwk.common.key_id.as_deref() == Some(key_id));
    let jwk = matches.next().ok_or(OidcError::UnknownKeyId)?;
    if matches.next().is_some() || !eligible(jwk, algorithm) {
        return Err(OidcError::InvalidSigningKey);
    }
    Ok(jwk)
}

fn eligible(jwk: &Jwk, algorithm: Algorithm) -> bool {
    let common = &jwk.common;
    if !matches!(common.public_key_use, None | Some(PublicKeyUse::Signature))
        || common
            .key_operations
            .as_ref()
            .is_some_and(|operations| !operations.contains(&KeyOperations::Verify))
        || common
            .key_algorithm
            .is_some_and(|key_algorithm| key_algorithm != KeyAlgorithm::from(algorithm))
    {
        return false;
    }
    match (algorithm, &jwk.algorithm) {
        (Algorithm::ES256, AlgorithmParameters::EllipticCurve(parameters)) => parameters.curve == EllipticCurve::P256,
        (
            Algorithm::RS256
            | Algorithm::RS384
            | Algorithm::RS512
            | Algorithm::PS256
            | Algorithm::PS384
            | Algorithm::PS512,
            AlgorithmParameters::RSA(_),
        ) => true,
        _ => false,
    }
}
