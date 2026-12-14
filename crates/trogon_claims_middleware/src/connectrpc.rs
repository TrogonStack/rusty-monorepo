//! Install [`BearerAuth`] as a ConnectRPC interceptor and read the caller with [`authenticated`].

use std::sync::Arc;

use connectrpc::interceptor::{StreamRequest, StreamResponse, UnaryRequest, UnaryResponse};
use connectrpc::{
    ConnectError, ErrorCode, Interceptor, Next, NextStream, PayloadStream, RequestContext, RequestHead, Spec,
};
use http::header::{CACHE_CONTROL, WWW_AUTHENTICATE};
use http::{HeaderMap, HeaderValue};
use trogon_claims::request::{ExtractRefinement, StepUpRequired, Unauthenticated};
use trogon_claims::{AuthenticatedPrincipal, ClaimSet, Principal};

use crate::{AuthenticationError, BearerAuth, BearerVerifier, ConcealmentReason, RejectionPolicy};

fn concealed() -> ConnectError {
    let mut headers = HeaderMap::new();
    headers.insert(CACHE_CONTROL, http::HeaderValue::from_static("no-store"));
    ConnectError::not_found("not found").with_headers(headers)
}

impl<V: BearerVerifier> BearerAuth<V> {
    /// Override the service default for the exact procedure named by a generated
    /// method spec. The last registration for a given procedure wins.
    #[must_use]
    pub fn with_method_rejection_policy(mut self, method: Spec, policy: RejectionPolicy) -> Self {
        Arc::make_mut(&mut self.methods).insert(method.procedure, policy);
        self
    }

    fn method_policy(&self, path: &str) -> RejectionPolicy {
        self.methods.get(path).copied().unwrap_or(self.policy)
    }

    fn handler_error(&self, policy: RejectionPolicy, error: ConnectError) -> ConnectError {
        if policy == RejectionPolicy::Challenge {
            return error;
        }
        let reason = match error.code {
            ErrorCode::Unauthenticated => ConcealmentReason::Unauthenticated,
            ErrorCode::PermissionDenied => ConcealmentReason::Forbidden,
            ErrorCode::NotFound => ConcealmentReason::NotFound,
            _ => return error,
        };
        self.observe(reason);
        concealed().with_source(error)
    }
}

fn rejection(error: AuthenticationError) -> ConnectError {
    let Some(challenge) = error.challenge() else {
        return ConnectError::unavailable("authentication unavailable");
    };
    challenged(challenge)
}

fn challenged(challenge: HeaderValue) -> ConnectError {
    let mut headers = HeaderMap::new();
    headers.insert(WWW_AUTHENTICATE, challenge);
    ConnectError::unauthenticated("authentication required").with_headers(headers)
}

#[connectrpc::async_trait]
impl<V: BearerVerifier> Interceptor for BearerAuth<V> {
    async fn intercept_head(&self, head: &mut RequestHead<'_>) -> Result<(), ConnectError> {
        let principal = self.authenticate(head.headers()).await.map_err(|error| {
            if self.conceal_authentication(self.method_policy(head.path()), error) {
                concealed()
            } else {
                rejection(error)
            }
        })?;
        head.extensions_mut().insert(principal);
        Ok(())
    }

    async fn intercept_unary(&self, req: UnaryRequest, next: Next<'_>) -> Result<UnaryResponse, ConnectError> {
        let policy = req.ctx.path().map_or(self.policy, |path| self.method_policy(path));
        next.run(req).await.map_err(|error| self.handler_error(policy, error))
    }

    async fn intercept_streaming(
        &self,
        req: StreamRequest,
        inbound: PayloadStream,
        next: NextStream<'_>,
    ) -> Result<StreamResponse, ConnectError> {
        let policy = req.ctx.path().map_or(self.policy, |path| self.method_policy(path));
        next.run(req, inbound)
            .await
            .map_err(|error| self.handler_error(policy, error))
    }
}

/// Read the principal established by the interceptor. A missing or mismatched
/// extension indicates a service configuration error.
pub fn authenticated<C: ClaimSet + Send + Sync + 'static>(
    ctx: &RequestContext,
) -> Result<AuthenticatedPrincipal<C>, ConnectError> {
    let principal = ctx
        .extensions()
        .get::<Arc<Principal<C>>>()
        .cloned()
        .ok_or_else(|| ConnectError::internal("missing authentication context"))?;
    AuthenticatedPrincipal::try_new(principal)
        .map_err(|error| ConnectError::internal("invalid authentication context").with_source(error))
}

/// Require the same typed kind, delegation and proof as the Axum extractor.
/// The transport must verify the request's proof before inserting
/// [`trogon_claims::request::PresentedProof`] into the request extensions.
pub fn refined<C: ClaimSet + Send + Sync + 'static, R: ExtractRefinement>(
    ctx: &RequestContext,
) -> Result<AuthenticatedPrincipal<C, R>, ConnectError> {
    R::refine_extensions(authenticated::<C>(ctx)?, ctx.extensions()).map_err(|error| {
        let response = match error {
            Unauthenticated::Forbidden(_) => ConnectError::permission_denied("permission denied"),
            _ => error
                .challenge_header()
                .map_or_else(|| ConnectError::internal("invalid authentication context"), challenged),
        };
        response.with_source(error)
    })
}

/// Convert a failed [`trogon_claims::request::StepUpRequirement::check`] to an
/// unauthenticated RPC error with the same RFC 9470 challenge as HTTP.
pub fn step_up(required: StepUpRequired) -> ConnectError {
    challenged(required.challenge_header()).with_source(required)
}
