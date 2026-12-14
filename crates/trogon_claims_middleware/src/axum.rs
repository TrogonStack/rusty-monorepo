//! Protect selected Axum routes with [`axum::middleware::from_fn_with_state`].

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::header::{CACHE_CONTROL, WWW_AUTHENTICATE};
use http::StatusCode;
use trogon_claims::axum::insert_shared_principal;

use crate::{BearerAuth, BearerVerifier, ConcealmentReason, RejectionPolicy};

fn concealed() -> Response {
    (StatusCode::NOT_FOUND, [(CACHE_CONTROL, "no-store")]).into_response()
}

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
            let response = next.run(request).await;
            if auth.policy == RejectionPolicy::Challenge {
                return response;
            }
            let reason = match response.status() {
                StatusCode::UNAUTHORIZED => ConcealmentReason::Unauthenticated,
                StatusCode::FORBIDDEN => ConcealmentReason::Forbidden,
                StatusCode::NOT_FOUND => ConcealmentReason::NotFound,
                _ => return response,
            };
            auth.observe(reason);
            concealed()
        }
        Err(error) if auth.conceal_authentication(auth.policy, error) => concealed(),
        Err(error) => match error.challenge() {
            Some(challenge) => (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, challenge)]).into_response(),
            None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        },
    }
}
