use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Path, State};
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use axum::Router;
use buffa_types::google::protobuf::StringValue;
use claims_server_example::proto::example::v1::{
    DocumentService, DOCUMENT_SERVICE_PRIVATE_GET_DOCUMENT_SPEC, DOCUMENT_SERVICE_PRIVATE_WATCH_DOCUMENT_SPEC,
};
use connectrpc::{ConnectError, Encodable, RequestContext, Response, ServiceRequest, ServiceResult, ServiceStream};
use futures_util::stream::try_unfold;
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

#[derive(Clone)]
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

pub fn routes(auth: BearerAuth<Verifier>, private: BearerAuth<Verifier>, documents: Documents) -> Router {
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
        .with_state(documents)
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

impl Revision {
    fn lookup(&self, caller: &AuthenticatedPrincipal, id: &str) -> Result<&'static str, LookupError> {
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
        if same_tenant && self.readers.contains(&caller.key().sub().as_str()) {
            Ok(self.body)
        } else {
            Err(LookupError::Forbidden)
        }
    }
}

struct Watch {
    documents: Documents,
    caller: AuthenticatedPrincipal,
    id: String,
    expires_at: Duration,
    started: bool,
}

fn expired() -> ConnectError {
    ConnectError::unauthenticated("credential expired")
}

impl Watch {
    fn remaining(&self) -> Result<Duration, ConnectError> {
        let now = (self.documents.now)().ok_or_else(|| ConnectError::unavailable("clock unavailable"))?;
        self.expires_at
            .checked_sub(now)
            .filter(|time| !time.is_zero())
            .ok_or_else(expired)
    }

    async fn next(mut self) -> Result<Option<(StringValue, Self)>, ConnectError> {
        if self.started {
            if self.id == "interrupted" {
                return Err(ConnectError::unavailable("subscription closed"));
            }
            let changed = tokio::time::timeout(self.remaining()?, self.documents.revisions.changed()).await;
            match changed {
                Err(_) => return Err(expired()),
                Ok(Err(_)) => return Ok(None),
                Ok(Ok(())) => {}
            }
        }

        // Read the body and grants from the same snapshot, including after a
        // wait or backpressure. No producer queues pre-authorized messages.
        let revision = self
            .documents
            .revisions
            .borrow_and_update()
            .lookup(&self.caller, &self.id)?;
        self.remaining()?;
        self.started = true;
        Ok(Some((StringValue::from(revision), self)))
    }
}

async fn read(
    State(documents): State<Documents>,
    caller: AuthenticatedPrincipal,
    Path(id): Path<String>,
) -> Result<&'static str, StatusCode> {
    documents
        .revisions
        .borrow()
        .lookup(&caller, &id)
        .map_err(|error| match error {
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
        Response::ok(StringValue::from(
            self.revisions.borrow().lookup(&caller, request.value)?,
        ))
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
        // Reject before establishing the stream so the interceptor can conceal
        // denied requests. The first poll must still check the latest state.
        self.revisions.borrow().lookup(&caller, request.value)?;
        let expiry = caller
            .primary_claims()
            .standard()
            .expires_at()
            .ok()
            .flatten()
            .ok_or_else(|| ConnectError::unauthenticated("expiration required"))?;
        let seconds = u64::try_from(expiry.secs()).map_err(|error| expired().with_source(error))?;
        let watch = Watch {
            documents: self.clone(),
            caller,
            id: request.value.to_owned(),
            expires_at: Duration::new(seconds, expiry.nanos()),
            started: false,
        };
        watch.remaining()?;
        let stream: ServiceStream<StringValue> = Box::pin(try_unfold(watch, Watch::next));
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
