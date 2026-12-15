use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::Path;
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use axum::Router;
use buffa_types::google::protobuf::StringValue;
use claims_server_example::proto::example::v1::{
    DocumentService, DOCUMENT_SERVICE_PRIVATE_GET_DOCUMENT_SPEC, DOCUMENT_SERVICE_PRIVATE_WATCH_DOCUMENT_SPEC,
};
use connectrpc::{ConnectError, Encodable, RequestContext, Response, ServiceRequest, ServiceResult, ServiceStream};
use http::StatusCode;
use tokio::sync::watch;
use trogon_claims::{AuthenticatedPrincipal, ClaimType, ClaimValue, DynamicClaims};
use trogon_claims_middleware::axum::require_bearer;
use trogon_claims_middleware::connectrpc::authenticated;
use trogon_claims_middleware::{BearerAuth, RejectionPolicy};

use crate::issuer::Verifier;

#[cfg(test)]
#[path = "documents_tests.rs"]
mod tests;

pub struct Revision {
    pub body: &'static str,
    pub readers: &'static [&'static str],
}

pub struct Documents {
    revisions: watch::Receiver<Revision>,
    now: Arc<dyn Fn() -> Option<Duration> + Send + Sync>,
}

impl Documents {
    pub fn new() -> (Self, watch::Sender<Revision>) {
        let (updates, revisions) = watch::channel(Revision {
            body: "budget v1",
            readers: &["reader", "editor"],
        });
        let now = Arc::new(|| SystemTime::now().duration_since(UNIX_EPOCH).ok());
        (Self { revisions, now }, updates)
    }
}

pub fn routes(auth: BearerAuth<Verifier>, private: BearerAuth<Verifier>) -> Router {
    let private_routes = Router::new()
        .route("/{id}", get(read))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(from_fn_with_state(private, require_bearer::<Verifier>));
    Router::new()
        .route(
            "/documents/{id}",
            get(read).layer(from_fn_with_state(auth, require_bearer::<Verifier>)),
        )
        .nest("/private/documents", private_routes)
}

pub fn rpc_policy(auth: BearerAuth<Verifier>) -> BearerAuth<Verifier> {
    auth.with_method_rejection_policy(DOCUMENT_SERVICE_PRIVATE_GET_DOCUMENT_SPEC, RejectionPolicy::Conceal)
        .with_method_rejection_policy(DOCUMENT_SERVICE_PRIVATE_WATCH_DOCUMENT_SPEC, RejectionPolicy::Conceal)
}

enum LookupError {
    Forbidden,
    Absent,
    Unavailable,
}

impl From<LookupError> for ConnectError {
    fn from(error: LookupError) -> Self {
        match error {
            LookupError::Forbidden => Self::permission_denied("document access denied"),
            LookupError::Absent => Self::not_found("document not found"),
            LookupError::Unavailable => Self::unavailable("document store unavailable"),
        }
    }
}

fn lookup(caller: &AuthenticatedPrincipal, id: &str) -> Result<&'static str, LookupError> {
    match id {
        "budget" | "interrupted" => {}
        "unavailable" => return Err(LookupError::Unavailable),
        _ => return Err(LookupError::Absent),
    }
    let tenant = ClaimType::try_new("tenant").expect("fixed tenant claim");
    let mut tenants = caller.primary().find_all(&tenant).map(|claim| claim.value());
    let same_tenant = matches!(
        (tenants.next(), tenants.next()),
        (Some(ClaimValue::Text(value)), None) if value.as_str() == "blue"
    );
    if same_tenant && matches!(caller.key().sub().as_str(), "reader" | "editor") {
        Ok("budget v1")
    } else {
        Err(LookupError::Forbidden)
    }
}

async fn read(caller: AuthenticatedPrincipal, Path(id): Path<String>) -> Result<&'static str, StatusCode> {
    lookup(&caller, &id).map_err(|error| match error {
        LookupError::Forbidden => StatusCode::FORBIDDEN,
        LookupError::Absent => StatusCode::NOT_FOUND,
        LookupError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    })
}

impl DocumentService for Documents {
    async fn get_document<'a>(
        &'a self,
        ctx: RequestContext,
        request: ServiceRequest<'_, StringValue>,
    ) -> ServiceResult<impl Encodable<StringValue> + Send + use<'a>> {
        let caller = authenticated::<DynamicClaims>(&ctx)?;
        Response::ok(StringValue::from(lookup(&caller, request.value)?))
    }

    async fn private_get_document<'a>(
        &'a self,
        ctx: RequestContext,
        request: ServiceRequest<'_, StringValue>,
    ) -> ServiceResult<impl Encodable<StringValue> + Send + use<'a>> {
        self.get_document(ctx, request).await
    }

    async fn watch_document(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, StringValue>,
    ) -> ServiceResult<ServiceStream<impl Encodable<StringValue> + Send + use<>>> {
        let caller = authenticated::<DynamicClaims>(&ctx)?;
        let revision = lookup(&caller, request.value)?;
        let first = Ok(StringValue::from(revision));
        let failure = (request.value == "interrupted").then(|| Err(ConnectError::unavailable("subscription closed")));
        let stream: ServiceStream<StringValue> =
            Box::pin(connectrpc::stream_iter(std::iter::once(first).chain(failure)));
        Response::ok(stream)
    }

    async fn private_watch_document(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, StringValue>,
    ) -> ServiceResult<ServiceStream<impl Encodable<StringValue> + Send + use<>>> {
        self.watch_document(ctx, request).await
    }
}
