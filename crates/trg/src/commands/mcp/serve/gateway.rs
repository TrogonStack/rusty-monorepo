//! The routes: `/mcp/<server>` relays to a configured server, `/healthz` says
//! what is configured.
//!
//! The gateway does not speak MCP. It relays HTTP, so a session belongs to the
//! upstream that assigned it (`Mcp-Session-Id` crosses unchanged) and a stream
//! is passed along as it arrives, which is what keeps one event from waiting on
//! the next.

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::{Path, Request, State};
use axum::http::header::{HeaderMap, CONNECTION, CONTENT_LENGTH, HOST, ORIGIN};
use axum::http::header::{PROXY_AUTHENTICATE, WWW_AUTHENTICATE};
use axum::http::{HeaderName, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, on, MethodFilter};
use axum::Router;
use serde::Serialize;
use tracing::{warn, Instrument};

use super::constants::{HOP_BY_HOP, MAX_REQUEST_BODY, SESSION_ID};
use super::failure::UpstreamError;
use super::guard::{check_bearer, check_origin, LocalToken, Rejection};
use super::reply::{json_response, rpc_error};
use super::telemetry::{record_failure, record_status, request_span};
use super::upstream::Outgoing;
use super::upstreams::Upstreams;

pub(super) struct Gateway {
    pub(super) token: LocalToken,
    pub(super) upstreams: Upstreams,
}

pub(super) fn router(gateway: Arc<Gateway>) -> Router {
    Router::new()
        .route(
            "/mcp/{server}",
            on(MethodFilter::POST.or(MethodFilter::GET).or(MethodFilter::DELETE), relay),
        )
        .route("/healthz", get(health))
        .with_state(gateway)
}

fn refuse(rejection: Rejection) -> Response {
    match rejection {
        Rejection::Forbidden(reason) => rpc_error(StatusCode::FORBIDDEN, &[], reason),
        // No `WWW-Authenticate`: it would invite the host to start an OAuth
        // discovery against this address, which has nothing to offer.
        Rejection::Unauthorized => rpc_error(
            StatusCode::UNAUTHORIZED,
            &[],
            "missing or wrong bearer token for the local MCP gateway",
        ),
    }
}

async fn relay(State(gateway): State<Arc<Gateway>>, Path(server): Path<String>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    if let Err(rejection) = check_origin(&parts.headers).and_then(|()| check_bearer(&parts.headers, &gateway.token)) {
        return refuse(rejection);
    }
    let Some(upstream) = gateway.upstreams.get(&server).await else {
        return rpc_error(
            StatusCode::NOT_FOUND,
            &[],
            &format!("no MCP server named `{server}` is configured"),
        );
    };

    let session = parts
        .headers
        .get(SESSION_ID)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let span = request_span(&server, &parts.method, session.as_deref());
    async {
        let Ok(body) = to_bytes(body, MAX_REQUEST_BODY).await else {
            return rpc_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                &[],
                "request body is too large or unreadable",
            );
        };

        let outgoing = Outgoing {
            method: parts.method,
            headers: forwardable(&parts.headers),
            body,
        };
        let result = match upstream {
            Ok(upstream) => {
                let result = upstream.forward(&outgoing).await;
                if matches!(result, Err(UpstreamError::Credentials(_))) {
                    // What this server holds no longer works, and a login
                    // made since may have replaced it: resolve again next time.
                    gateway.upstreams.evict(&server, &upstream).await;
                }
                result
            }
            Err(failure) => Err(failure),
        };
        match result {
            Ok(response) => {
                record_status(&tracing::Span::current(), response.status());
                relayed(response)
            }
            Err(failure) => {
                record_failure(&tracing::Span::current(), failure.error_type());
                failed(&server, &outgoing.body, &failure)
            }
        }
    }
    .instrument(span)
    .await
}

/// A failure is answered with 502, never with what the upstream said: a 401 or
/// a `WWW-Authenticate` reaching the host would send it into an OAuth flow
/// against this address, which cannot complete one.
fn failed(server: &str, request_body: &[u8], failure: &UpstreamError) -> Response {
    warn!(
        server,
        error_type = failure.error_type(),
        "request could not be relayed"
    );
    rpc_error(StatusCode::BAD_GATEWAY, request_body, &failure.to_string())
}

/// The request's headers minus what describes the host's own connection, and
/// minus the credentials and origin that are meant for this gateway only.
fn forwardable(incoming: &HeaderMap) -> HeaderMap {
    let mut headers = incoming.clone();
    for name in connection_tokens(incoming) {
        headers.remove(name);
    }
    for name in HOP_BY_HOP {
        headers.remove(name);
    }
    for name in [HOST, ORIGIN, CONTENT_LENGTH, axum::http::header::AUTHORIZATION] {
        headers.remove(name);
    }
    headers
}

/// Names the sender listed in `Connection` as meant for the next hop only.
fn connection_tokens(headers: &HeaderMap) -> Vec<HeaderName> {
    headers
        .get_all(CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|token| HeaderName::from_bytes(token.trim().as_bytes()).ok())
        .collect()
}

/// The upstream's answer, passed on as the body arrives.
fn relayed(upstream: reqwest::Response) -> Response {
    let status = upstream.status();
    let mut headers = upstream.headers().clone();
    for name in connection_tokens(&headers) {
        headers.remove(name);
    }
    for name in HOP_BY_HOP {
        headers.remove(name);
    }
    // Whatever the status: a 403 `insufficient_scope` challenge would start an
    // OAuth discovery from the host against this address just as a 401 would.
    headers.remove(WWW_AUTHENTICATE);
    headers.remove(PROXY_AUTHENTICATE);
    let mut response = Response::new(Body::from_stream(upstream.bytes_stream()));
    *response.status_mut() = status;
    *response.headers_mut() = headers;
    response
}

#[derive(Serialize)]
struct Health<'a> {
    status: &'static str,
    servers: Vec<HealthServer<'a>>,
}

#[derive(Serialize)]
struct HealthServer<'a> {
    name: &'a str,
    /// Whether a request has already resolved this server's credentials.
    resolved: bool,
}

async fn health(State(gateway): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if let Err(rejection) = check_origin(&headers) {
        return refuse(rejection);
    }
    let servers = gateway
        .upstreams
        .state()
        .into_iter()
        .map(|(name, resolved)| HealthServer { name, resolved })
        .collect();
    json_response(StatusCode::OK, &Health { status: "ok", servers }).into_response()
}

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;
