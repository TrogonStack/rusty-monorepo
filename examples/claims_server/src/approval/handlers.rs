use std::sync::Arc;

use axum::extract::{Path, State};
use axum::middleware::from_fn_with_state;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::Router;
use buffa_types::google::protobuf::StringValue;
use buffa_types::Empty;
use connectrpc::{ConnectError, Encodable, RequestContext, Response, ServiceRequest, ServiceResult};
use http::StatusCode;
use sqlx::PgPool;
use trogon_claims::DynamicClaims;
use trogon_claims_middleware::axum::require_bearer;
use trogon_claims_middleware::connectrpc::refined;
use trogon_claims_middleware::{BearerAuth, BearerVerifier, RejectionPolicy};
use trogon_claims_spicedb::SpiceDb;

use super::{delegated, direct, ApprovalError, Approvals, DelegatedCaller, DirectCaller, RequestError};
use crate::proto::example::v1::{ApprovalService, APPROVAL_SERVICE_PRIVATE_APPROVE_SPEC};

/// Install one verifier on both transports. Only the private procedure and route
/// conceal rejected credentials and authorization failures.
pub fn routes<V: BearerVerifier<Claims = DynamicClaims>>(
    auth: BearerAuth<V>,
    permissions: SpiceDb,
    pool: PgPool,
) -> Router {
    let app = Approvals { permissions, pool };
    let private = auth.clone().with_rejection_policy(RejectionPolicy::Conceal);
    let rpc_auth = auth
        .clone()
        .with_method_rejection_policy(APPROVAL_SERVICE_PRIVATE_APPROVE_SPEC, RejectionPolicy::Conceal);
    let rpc = connectrpc::Router::new()
        .add_service(Arc::new(app.clone()))
        .into_axum_service()
        .with_interceptor(rpc_auth);

    Router::new()
        .route("/documents/{id}/approve", post(approve))
        .route("/documents/{id}/approve-on-behalf-of", post(approve_on_behalf_of))
        .route_layer(from_fn_with_state(auth, require_bearer::<V>))
        .route(
            "/private/documents/{id}/approve",
            post(approve).layer(from_fn_with_state(private, require_bearer::<V>)),
        )
        .with_state(app)
        .fallback_service(rpc)
}

async fn approve(
    State(app): State<Approvals>,
    caller: DirectCaller,
    Path(id): Path<String>,
) -> Result<StatusCode, RequestError> {
    app.approve(direct(caller)?, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn approve_on_behalf_of(
    State(app): State<Approvals>,
    caller: DelegatedCaller,
    Path(id): Path<String>,
) -> Result<StatusCode, RequestError> {
    app.approve(delegated(caller)?, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

impl ApprovalService for Approvals {
    async fn approve<'a>(
        &'a self,
        ctx: RequestContext,
        request: ServiceRequest<'_, StringValue>,
    ) -> ServiceResult<impl Encodable<Empty> + Send + use<'a>> {
        let caller: DirectCaller = refined(&ctx)?;
        self.approve(direct(caller)?, request.value).await?;
        Response::ok(Empty::default())
    }

    async fn approve_on_behalf_of<'a>(
        &'a self,
        ctx: RequestContext,
        request: ServiceRequest<'_, StringValue>,
    ) -> ServiceResult<impl Encodable<Empty> + Send + use<'a>> {
        let caller: DelegatedCaller = refined(&ctx)?;
        self.approve(delegated(caller)?, request.value).await?;
        Response::ok(Empty::default())
    }

    async fn private_approve<'a>(
        &'a self,
        ctx: RequestContext,
        request: ServiceRequest<'_, StringValue>,
    ) -> ServiceResult<impl Encodable<Empty> + Send + use<'a>> {
        ApprovalService::approve(self, ctx, request).await
    }
}

impl From<RequestError> for ConnectError {
    fn from(error: RequestError) -> Self {
        let public = match error {
            RequestError::Invalid(_) => Self::invalid_argument("invalid document"),
            RequestError::Denied | RequestError::Approval(ApprovalError::Forbidden) => {
                Self::permission_denied("approval denied")
            }
            RequestError::Approval(ApprovalError::NotFound) => Self::not_found("document not found"),
            RequestError::Approval(ApprovalError::Conflict) => Self::aborted("document is no longer pending"),
            RequestError::Check(_) | RequestError::Approval(ApprovalError::Storage(_)) => {
                Self::unavailable("approval unavailable")
            }
        };
        public.with_source(error)
    }
}

impl IntoResponse for RequestError {
    fn into_response(self) -> axum::response::Response {
        ConnectError::from(self).code.http_status().into_response()
    }
}
