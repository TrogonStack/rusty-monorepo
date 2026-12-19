use std::sync::Arc;

use axum::extract::{OriginalUri, Path, Request, State};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use http::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use http::uri::Authority;
use http::{StatusCode, Uri};
use sqlx::PgPool;
use trogon_claims::constants::{CHALLENGE_DPOP, CHALLENGE_DPOP_INVALID_TOKEN};
use trogon_claims_jwt::DpopVerifier;
use trogon_claims_middleware::VerificationError;
use trogon_claims_spicedb::SpiceDb;

use super::{Approvals, Directory, RequestError};

struct DpopApprovals {
    verifier: DpopVerifier,
    authority: Authority,
    approvals: Approvals,
}

/// Serve direct approvals on a dedicated HTTPS listener. Supply the trusted
/// public authority and mount the router before any path rewriting.
pub fn dpop_routes(
    verifier: DpopVerifier,
    authority: Authority,
    permissions: SpiceDb,
    pool: PgPool,
    directory: impl Directory,
) -> Router {
    Router::new()
        .route("/documents/{id}/approve", post(approve))
        .with_state(Arc::new(DpopApprovals {
            verifier,
            authority,
            approvals: Approvals::new(permissions, pool, directory),
        }))
}

async fn approve(
    State(app): State<Arc<DpopApprovals>>,
    OriginalUri(uri): OriginalUri,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Ok(target) = Uri::builder()
        .scheme("https")
        .authority(app.authority.clone())
        .path_and_query(uri.path())
        .build()
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let headers = request.headers();
    let caller = match app.verifier.verify(request.method(), &target, headers).await {
        Ok(caller) => caller,
        Err(VerificationError::Unavailable) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        Err(VerificationError::Invalid) => {
            let challenge = if headers.contains_key(AUTHORIZATION) && headers.contains_key("dpop") {
                CHALLENGE_DPOP_INVALID_TOKEN
            } else {
                CHALLENGE_DPOP
            };
            return (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, challenge)]).into_response();
        }
    };
    let Ok(caller) = caller.try_direct() else {
        return RequestError::Denied.into_response();
    };
    app.approvals
        .approve_direct(caller, &id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .into_response()
}
