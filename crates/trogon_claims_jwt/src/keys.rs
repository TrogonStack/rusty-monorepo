use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, Jwk, JwkSet, KeyAlgorithm, KeyOperations, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey};
use reqwest::{Client, StatusCode, Url};
use tokio::sync::{Mutex, RwLock};
use tokio::time::{timeout, Instant};
use trogon_claims_middleware::VerificationError;

use crate::constants::MAX_JWKS_BYTES;

type Keys = HashMap<String, Arc<DecodingKey>>;
type Lookup = Result<Arc<DecodingKey>, VerificationError>;

pub(crate) struct KeySource {
    client: Client,
    url: Url,
    algorithm: Algorithm,
    timeout: Duration,
    ttl: Duration,
    refresh_interval: Duration,
    cache: RwLock<Option<(Instant, Keys)>>,
    refresh: Mutex<Option<Instant>>,
}

impl KeySource {
    pub(crate) fn new(
        client: Client,
        url: Url,
        algorithm: Algorithm,
        timeout: Duration,
        ttl: Duration,
        refresh_interval: Duration,
    ) -> Self {
        Self {
            client,
            url,
            algorithm,
            timeout,
            ttl,
            refresh_interval,
            cache: RwLock::default(),
            refresh: Mutex::default(),
        }
    }

    pub(crate) fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    pub(crate) async fn get(&self, id: &str) -> Lookup {
        timeout(self.timeout, self.lookup(id))
            .await
            .unwrap_or(Err(VerificationError::Unavailable))
    }

    async fn cached(&self, id: &str) -> Option<Lookup> {
        let cache = self.cache.read().await;
        let (loaded, keys) = cache.as_ref()?;
        let age = loaded.elapsed();
        if age >= self.ttl {
            return None;
        }
        if let Some(key) = keys.get(id) {
            return Some(Ok(Arc::clone(key)));
        }
        (age < self.refresh_interval).then_some(Err(VerificationError::Invalid))
    }

    async fn lookup(&self, id: &str) -> Lookup {
        if let Some(result) = self.cached(id).await {
            return result;
        }
        // Serialize fetches, while letting other callers use unexpired keys.
        let mut last_failure = self.refresh.lock().await;
        if let Some(result) = self.cached(id).await {
            return result;
        }
        if last_failure.is_some_and(|failed| failed.elapsed() < self.refresh_interval) {
            return Err(VerificationError::Unavailable);
        }
        // Reserve a retry interval even if this caller times out or is cancelled.
        *last_failure = Some(Instant::now());
        let Some(keys) = self.fetch().await else {
            *last_failure = Some(Instant::now());
            return Err(VerificationError::Unavailable);
        };
        let result = keys.get(id).cloned().ok_or(VerificationError::Invalid);
        *self.cache.write().await = Some((Instant::now(), keys));
        *last_failure = None;
        result
    }

    // Network and key parser diagnostics may contain source details. Expose
    // only availability to the middleware.
    async fn fetch(&self) -> Option<Keys> {
        let mut response = self.client.get(self.url.clone()).send().await.ok()?;
        if response.status() != StatusCode::OK
            || response
                .content_length()
                .is_some_and(|size| size > MAX_JWKS_BYTES as u64)
        {
            return None;
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if chunk.len() > MAX_JWKS_BYTES - body.len() {
                return None;
            }
            body.extend_from_slice(&chunk);
        }
        let set = serde_json::from_slice::<JwkSet>(&body).ok()?;
        let mut keys = HashMap::new();
        for key in set.keys {
            if !self.eligible(&key) {
                continue;
            }
            let Some(id) = key.common.key_id.as_ref().filter(|id| !id.trim().is_empty()) else {
                continue;
            };
            let decoded = DecodingKey::from_jwk(&key).ok()?;
            if keys.insert(id.clone(), Arc::new(decoded)).is_some() {
                return None;
            }
        }
        (!keys.is_empty()).then_some(keys)
    }

    fn eligible(&self, key: &Jwk) -> bool {
        let common = &key.common;
        if !matches!(common.public_key_use, None | Some(PublicKeyUse::Signature))
            || common
                .key_operations
                .as_ref()
                .is_some_and(|ops| !ops.contains(&KeyOperations::Verify))
            || common
                .key_algorithm
                .is_some_and(|alg| alg != KeyAlgorithm::from(self.algorithm))
        {
            return false;
        }
        match (self.algorithm, &key.algorithm) {
            (Algorithm::ES256, AlgorithmParameters::EllipticCurve(ec)) => ec.curve == EllipticCurve::P256,
            (Algorithm::RS256, AlgorithmParameters::RSA(_)) => true,
            _ => false,
        }
    }
}
