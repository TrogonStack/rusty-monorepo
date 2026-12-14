//! Authentication for HTTP services and ConnectRPC methods.
//!
//! The application implements [`BearerVerifier`] once. [`BearerAuth`] accepts
//! one bearer credential and shares only the resulting principal through
//! request extensions. Protect HTTP routes with the `axum` feature or install
//! the `connectrpc` interceptor on an RPC service. Both features are opt-in.
//! A successful verification establishes identity. Authorization remains a
//! decision for each operation.

use std::future::Future;
use std::sync::Arc;

use http::header::AUTHORIZATION;
use http::HeaderMap;
use trogon_claims::{ClaimSet, Principal};

#[cfg(feature = "axum")]
pub mod axum;
#[cfg(feature = "connectrpc")]
pub mod connectrpc;

/// A borrowed credential with the HTTP scheme removed. Its contents are
/// untrusted until the application verifier succeeds.
pub struct BearerToken<'a>(&'a str);

impl<'a> BearerToken<'a> {
    /// Expose the credential only to the verification implementation.
    pub fn expose_for_verification(&self) -> &'a str {
        self.0
    }

    fn extract(headers: &'a HeaderMap) -> Result<Self, AuthenticationError> {
        let mut values = headers.get_all(AUTHORIZATION).iter();
        let value = values.next().ok_or(AuthenticationError::Missing)?;
        if values.next().is_some() {
            return Err(AuthenticationError::Invalid);
        }
        let Some((scheme, rest)) = value.to_str().ok().and_then(|text| text.split_once(' ')) else {
            return Err(AuthenticationError::Invalid);
        };
        let token = rest.trim_start_matches(' ');
        let content = token.trim_end_matches('=');
        if !scheme.eq_ignore_ascii_case("Bearer")
            || content.is_empty()
            || !content
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+/".contains(&b))
        {
            return Err(AuthenticationError::Invalid);
        }
        Ok(Self(token))
    }
}

/// Only these categories leave the verifier. Record internal causes in the
/// application without recording credentials.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerificationError {
    Invalid,
    Unavailable,
}

/// Accept a credential only after verifying it against application policy.
/// For JWTs this includes signature, algorithm, issuer, audience and lifetime.
/// Bound any external I/O here. Connect's head check precedes the RPC deadline.
pub trait BearerVerifier: Send + Sync + 'static {
    type Claims: ClaimSet + Send + Sync + 'static;

    fn verify(
        &self,
        token: BearerToken<'_>,
    ) -> impl Future<Output = Result<Principal<Self::Claims>, VerificationError>> + Send;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthenticationError {
    Missing,
    Invalid,
    Unavailable,
}

impl From<VerificationError> for AuthenticationError {
    fn from(error: VerificationError) -> Self {
        match error {
            VerificationError::Invalid => Self::Invalid,
            VerificationError::Unavailable => Self::Unavailable,
        }
    }
}

impl AuthenticationError {
    /// HTTP challenge for [RFC 6750 section 3](https://www.rfc-editor.org/rfc/rfc6750#section-3).
    pub fn challenge(self) -> Option<http::HeaderValue> {
        match self {
            Self::Missing => Some(http::HeaderValue::from_static("Bearer")),
            Self::Invalid => Some(http::HeaderValue::from_static("Bearer error=\"invalid_token\"")),
            Self::Unavailable => None,
        }
    }
}

/// Controls how the transport presents access failures on protected endpoints.
/// Authentication and application authorization still run under both policies.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RejectionPolicy {
    /// Preserve bearer challenges and application responses.
    #[default]
    Challenge,
    /// Give authentication failures, permission denials and missing resources
    /// the same non-cacheable not-found response.
    Conceal,
}

/// Local observation only. No credentials or handler details are included.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConcealmentReason {
    /// No bearer credential was supplied.
    Missing,
    /// The supplied credential was malformed or rejected.
    Invalid,
    /// A downstream check required authentication.
    Unauthenticated,
    Forbidden,
    NotFound,
}

/// Clones share the verifier. Each request gets its own verification result.
pub struct BearerAuth<V> {
    verifier: Arc<V>,
    policy: RejectionPolicy,
    observer: Option<Arc<dyn Fn(ConcealmentReason) + Send + Sync>>,
    #[cfg(feature = "connectrpc")]
    methods: Arc<std::collections::HashMap<&'static str, RejectionPolicy>>,
}

impl<V> Clone for BearerAuth<V> {
    fn clone(&self) -> Self {
        Self {
            verifier: Arc::clone(&self.verifier),
            policy: self.policy,
            observer: self.observer.clone(),
            #[cfg(feature = "connectrpc")]
            methods: Arc::clone(&self.methods),
        }
    }
}

impl<V: BearerVerifier> BearerAuth<V> {
    pub fn new(verifier: V) -> Self {
        Self {
            verifier: Arc::new(verifier),
            policy: RejectionPolicy::default(),
            observer: None,
            #[cfg(feature = "connectrpc")]
            methods: Arc::default(),
        }
    }

    /// Set the default for this layer or interceptor. Other clones are unaffected.
    #[must_use]
    pub fn with_rejection_policy(mut self, policy: RejectionPolicy) -> Self {
        self.policy = policy;
        self
    }

    /// Observe each concealed response locally. The callback runs inline and
    /// should return promptly. Use it for counters or structured events.
    #[must_use]
    pub fn with_concealment_observer(mut self, observe: impl Fn(ConcealmentReason) + Send + Sync + 'static) -> Self {
        self.observer = Some(Arc::new(observe));
        self
    }

    #[cfg(any(feature = "axum", feature = "connectrpc"))]
    fn observe(&self, reason: ConcealmentReason) {
        if let Some(observer) = &self.observer {
            observer(reason);
        }
    }

    #[cfg(any(feature = "axum", feature = "connectrpc"))]
    fn conceal_authentication(&self, policy: RejectionPolicy, error: AuthenticationError) -> bool {
        if policy == RejectionPolicy::Challenge {
            return false;
        }
        self.observe(match error {
            AuthenticationError::Missing => ConcealmentReason::Missing,
            AuthenticationError::Invalid => ConcealmentReason::Invalid,
            AuthenticationError::Unavailable => return false,
        });
        true
    }

    /// Authenticate the request once and require an authenticated primary.
    pub async fn authenticate(&self, headers: &HeaderMap) -> Result<Arc<Principal<V::Claims>>, AuthenticationError> {
        let principal = self.verifier.verify(BearerToken::extract(headers)?).await?;
        if !principal.is_authenticated() {
            return Err(AuthenticationError::Invalid);
        }
        Ok(Arc::new(principal))
    }
}
