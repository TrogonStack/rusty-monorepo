//! One configured MCP server, as the gateway reaches it.

use axum::body::Bytes;
use axum::http::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use axum::http::Method;
use oauth2::TokenResponse;
use rmcp::transport::auth::{AuthClient, AuthError};
use secrecy::{ExposeSecret, SecretString};

use super::failure::UpstreamError;
use crate::commands::mcp::proxy::{authorized_client, credentials};
use crate::commands::mcp::McpContext;
use crate::oauth::{EnsureError, Reuse};

/// A request the host made, ready to be sent on to the server.
pub(super) struct Outgoing {
    pub(super) method: Method,
    pub(super) headers: HeaderMap,
    pub(super) body: Bytes,
}

/// What it takes to reach one server: its resolved address and headers, and
/// the OAuth client when it uses one. Built on the first request that names
/// the server and kept after that.
pub(super) struct Upstream {
    server: String,
    url: reqwest::Url,
    headers: HeaderMap,
    auth: Option<AuthClient<reqwest::Client>>,
    client: reqwest::Client,
}

impl Upstream {
    #[cfg(test)]
    pub(super) fn assembled(
        server: &str,
        url: reqwest::Url,
        headers: HeaderMap,
        auth: Option<AuthClient<reqwest::Client>>,
    ) -> Self {
        Self {
            server: server.to_owned(),
            url,
            headers,
            auth,
            client: reqwest::Client::new(),
        }
    }

    pub(super) async fn connect(ctx: &McpContext, client: reqwest::Client) -> Result<Self, UpstreamError> {
        let server = ctx.server_name.clone();
        let profile = ctx.endpoint()?;
        let url = reqwest::Url::parse(profile.url.expose_secret()).map_err(|error| UpstreamError::Endpoint {
            server: server.clone(),
            what: "the configured URL".to_owned(),
            cause: Box::new(error),
        })?;

        let mut headers = HeaderMap::new();
        for (name, secret) in &profile.http_headers {
            let mut value = HeaderValue::from_str(secret.expose_secret()).map_err(|error| UpstreamError::Endpoint {
                server: server.clone(),
                what: format!("the value of header `{name}`"),
                cause: Box::new(error),
            })?;
            value.set_sensitive(true);
            headers.insert(name.clone(), value);
        }

        // Never opens a browser: a gateway has no terminal to ask on, so a
        // server that is signed out is answered with the command that signs it in.
        let outcome = credentials(ctx, Reuse::ExistingOnly).await?;
        let auth = authorized_client(&server, outcome).await?;
        Ok(Self {
            server,
            url,
            headers,
            auth,
            client,
        })
    }

    /// Sends `request` upstream. A server that answers 401 gets one refreshed
    /// token and one more try; a second 401 is the credential's fault, not a
    /// stale token's, and the host is told to sign in again.
    pub(super) async fn forward(&self, request: &Outgoing) -> Result<reqwest::Response, UpstreamError> {
        let token = match &self.auth {
            Some(auth) => Some(
                auth.get_access_token()
                    .await
                    .map_err(|error| EnsureError::for_failed_token(&self.server, error))?,
            ),
            None => None,
        };
        let response = self.send(request, token.as_deref()).await?;
        if response.status() != reqwest::StatusCode::UNAUTHORIZED {
            return Ok(response);
        }

        let (Some(auth), Some(rejected)) = (&self.auth, token) else {
            return Err(UpstreamError::StaticCredentialRejected(self.server.clone()));
        };
        let fresh = self.refresh_after(auth, &SecretString::from(rejected)).await?;
        let retried = self.send(request, Some(fresh.expose_secret())).await?;
        if retried.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(EnsureError::unusable(&self.server, AuthError::AuthorizationRequired).into());
        }
        Ok(retried)
    }

    /// A token that is not `rejected`, refreshing only if nobody has.
    ///
    /// The manager is held for the whole of it, so requests that all met the
    /// same 401 queue here and the first one refreshes. The rest find a new
    /// token already stored and use it, which is one refresh per server rather
    /// than one per request.
    async fn refresh_after(
        &self,
        auth: &AuthClient<reqwest::Client>,
        rejected: &SecretString,
    ) -> Result<SecretString, EnsureError> {
        let manager = auth.auth_manager.lock().await;
        let current = manager
            .get_access_token()
            .await
            .map_err(|error| EnsureError::for_failed_token(&self.server, error))?;
        if current != *rejected.expose_secret() {
            return Ok(SecretString::from(current));
        }
        let refreshed = manager
            .refresh_token()
            .await
            .map_err(|error| EnsureError::for_failed_token(&self.server, error))?;
        Ok(SecretString::from(refreshed.access_token().secret().clone()))
    }

    async fn send(&self, request: &Outgoing, token: Option<&str>) -> Result<reqwest::Response, UpstreamError> {
        let mut headers = request.headers.clone();
        for (name, value) in &self.headers {
            headers.insert(name.clone(), value.clone());
        }
        if let Some(token) = token {
            let mut value =
                HeaderValue::from_str(&format!("Bearer {token}")).map_err(|error| UpstreamError::Endpoint {
                    server: self.server.clone(),
                    what: "the access token as a header value".to_owned(),
                    cause: Box::new(error),
                })?;
            value.set_sensitive(true);
            headers.insert(AUTHORIZATION, value);
        }
        self.client
            .request(request.method.clone(), self.url.clone())
            .headers(headers)
            .body(request.body.clone())
            .send()
            .await
            .map_err(|error| UpstreamError::Unreachable {
                server: self.server.clone(),
                cause: error.without_url(),
            })
    }
}
