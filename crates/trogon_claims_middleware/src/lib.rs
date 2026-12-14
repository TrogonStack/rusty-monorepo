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

/// Clones share the verifier. Each request gets its own verification result.
pub struct BearerAuth<V>(Arc<V>);

impl<V> Clone for BearerAuth<V> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<V: BearerVerifier> BearerAuth<V> {
    pub fn new(verifier: V) -> Self {
        Self(Arc::new(verifier))
    }

    /// Authenticate the request once and require an authenticated primary.
    pub async fn authenticate(&self, headers: &HeaderMap) -> Result<Arc<Principal<V::Claims>>, AuthenticationError> {
        let principal = self.0.verify(BearerToken::extract(headers)?).await?;
        if !principal.is_authenticated() {
            return Err(AuthenticationError::Invalid);
        }
        Ok(Arc::new(principal))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RejectionPolicy {
    #[default]
    Challenge,
    Conceal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConcealmentReason {
    Missing,
    Invalid,
    Unauthenticated,
    Forbidden,
    NotFound,
}

impl<V: BearerVerifier> BearerAuth<V> {
    pub fn with_rejection_policy(self, _policy: RejectionPolicy) -> Self {
        self
    }

    pub fn with_concealment_observer(self, _observe: impl Fn(ConcealmentReason) + Send + Sync + 'static) -> Self {
        self
    }

    #[cfg(feature = "connectrpc")]
    pub fn with_method_rejection_policy(self, _method: ::connectrpc::Spec, _policy: RejectionPolicy) -> Self {
        self
    }
}
