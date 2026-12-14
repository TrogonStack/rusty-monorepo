//! Install [`BearerAuth`] as a ConnectRPC interceptor and read the caller with [`authenticated`].

use std::sync::Arc;

use connectrpc::{ConnectError, Interceptor, RequestContext, RequestHead};
use http::header::WWW_AUTHENTICATE;
use http::HeaderMap;
use trogon_claims::{AuthenticatedPrincipal, ClaimSet, Principal};

use crate::{AuthenticationError, BearerAuth, BearerVerifier};

fn rejection(error: AuthenticationError) -> ConnectError {
    let Some(challenge) = error.challenge() else {
        return ConnectError::unavailable("authentication unavailable");
    };
    let mut headers = HeaderMap::new();
    headers.insert(WWW_AUTHENTICATE, challenge);
    ConnectError::unauthenticated("authentication required").with_headers(headers)
}

#[connectrpc::async_trait]
impl<V: BearerVerifier> Interceptor for BearerAuth<V> {
    async fn intercept_head(&self, head: &mut RequestHead<'_>) -> Result<(), ConnectError> {
        let principal = self.authenticate(head.headers()).await.map_err(rejection)?;
        head.extensions_mut().insert(principal);
        Ok(())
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
