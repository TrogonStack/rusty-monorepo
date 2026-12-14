#[cfg(feature = "axum")]
use axum_core::response::{IntoResponse, Response};
#[cfg(feature = "axum")]
use http::header::WWW_AUTHENTICATE;
use http::{HeaderValue, StatusCode};
use thiserror::Error;

use crate::authenticated_principal::RefinementError;
use crate::constants::{
    CHALLENGE_BEARER, CHALLENGE_BEARER_INVALID_TOKEN, CHALLENGE_DPOP, CHALLENGE_DPOP_INVALID_TOKEN,
};
use crate::credential_outcome::CredentialOutcome;
use crate::verified_binding::{BindingError, BindingMethod};

// Preserve the existing Axum rejection name.
pub use self::UnauthenticatedError as Unauthenticated;

/// Request refusal and its HTTP response. Bearer challenges follow
/// [RFC 6750 §3](https://www.rfc-editor.org/rfc/rfc6750.html#section-3), including
/// omitting an error when credentials are absent. DPoP challenges use the scheme
/// defined in [RFC 9449 §7.1](https://www.rfc-editor.org/rfc/rfc9449.html#section-7.1).
/// Credential and proof validation remain the middleware's responsibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum UnauthenticatedError {
    #[error("no principal was attached to the request")]
    LayerMissing,
    #[error("the request is not authenticated")]
    Anonymous(CredentialOutcome),
    #[error("the request presented no proof of possession")]
    BindingRequired(BindingMethod),
    #[error("the proof of possession does not match the token")]
    BindingRejected {
        method: BindingMethod,
        #[source]
        error: BindingError,
    },
    #[error("the principal does not satisfy the required refinement")]
    Forbidden(#[source] RefinementError),
}

impl UnauthenticatedError {
    pub fn status(&self) -> StatusCode {
        match self {
            Self::LayerMissing => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Anonymous(_) | Self::BindingRequired(_) | Self::BindingRejected { .. } => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
        }
    }

    /// HTTP `WWW-Authenticate` value for rejections that require a challenge.
    pub fn challenge_header(&self) -> Option<HeaderValue> {
        self.challenge().map(HeaderValue::from_static)
    }

    fn challenge(&self) -> Option<&'static str> {
        match self {
            Self::LayerMissing | Self::Forbidden(_) => None,
            Self::Anonymous(CredentialOutcome::Rejected(_)) => Some(CHALLENGE_BEARER_INVALID_TOKEN),
            Self::Anonymous(_) => Some(CHALLENGE_BEARER),
            Self::BindingRequired(BindingMethod::Dpop) => Some(CHALLENGE_DPOP),
            Self::BindingRequired(_) => Some(CHALLENGE_BEARER),
            Self::BindingRejected {
                method: BindingMethod::Dpop,
                ..
            } => Some(CHALLENGE_DPOP_INVALID_TOKEN),
            Self::BindingRejected { .. } => Some(CHALLENGE_BEARER_INVALID_TOKEN),
        }
    }
}

#[cfg(feature = "axum")]
impl IntoResponse for UnauthenticatedError {
    fn into_response(self) -> Response {
        let status = self.status();
        match self.challenge_header() {
            Some(challenge) => (status, [(WWW_AUTHENTICATE, challenge)], ()).into_response(),
            None => status.into_response(),
        }
    }
}
