//! Protect selected Axum routes with [`axum::middleware::from_fn_with_state`].

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::header::WWW_AUTHENTICATE;
use http::StatusCode;
use trogon_claims::axum::insert_shared_principal;

use crate::{BearerAuth, BearerVerifier};

/// Verify before extraction. Handlers can use the existing
/// [`trogon_claims::AuthenticatedPrincipal`] extractor, including refinements.
pub async fn require_bearer<V: BearerVerifier>(
    State(auth): State<BearerAuth<V>>,
    mut request: Request,
    next: Next,
) -> Response {
    match auth.authenticate(request.headers()).await {
        Ok(principal) => {
            insert_shared_principal(&mut request, principal);
            next.run(request).await
        }
        Err(error) => match error.challenge() {
            Some(challenge) => (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, challenge)]).into_response(),
            None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        },
    }
}
