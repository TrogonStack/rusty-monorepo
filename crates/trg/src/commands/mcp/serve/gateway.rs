//! The routes: `/mcp/<server>` relays to a configured server, `/-/readiness`
//! and `/-/liveness` answer the platform's probes, and [`super::login`] lets a
//! host sign in.
//!
//! The gateway does not speak MCP. It relays HTTP, so a session belongs to the
//! upstream that assigned it (`Mcp-Session-Id` crosses unchanged) and a stream
//! is passed along as it arrives, which is what keeps one event from waiting on
//! the next.

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::{Path, RawQuery, Request, State};
use axum::http::header::{HeaderMap, HeaderValue, CONNECTION, CONTENT_LENGTH, HOST, ORIGIN};
use axum::http::header::{CONTENT_SECURITY_POLICY, PROXY_AUTHENTICATE, WWW_AUTHENTICATE, X_CONTENT_TYPE_OPTIONS};
use axum::http::uri::Authority;
use axum::http::{HeaderName, StatusCode};
use axum::response::Response;
use axum::routing::{get, on, MethodFilter};
use axum::Router;
use futures_util::StreamExt as _;
use tracing::{warn, Instrument};

use super::constants::{HOP_BY_HOP, MAX_REQUEST_BODY, SESSION_ID};
use super::failure::UpstreamError;
use super::guard::{authority, check_bearer, check_origin, LocalToken, Rejection};
use super::login::{self, challenge, Logins, SignIn};
use super::readiness::{Open, Readiness};
use super::reply::rpc_error;
use super::telemetry::{record_failure, record_status, request_span};
use super::upstream::Outgoing;
use super::upstreams::Upstreams;

pub(super) struct Gateway {
    /// `None` when `[mcp.serve]` names no token: loopback and the `Host` and
    /// `Origin` checks are then the only gate.
    pub(super) token: Option<LocalToken>,
    pub(super) upstreams: Arc<Upstreams>,
    pub(super) readiness: Readiness,
}

impl Gateway {
    pub(super) fn new(token: Option<LocalToken>, upstreams: Upstreams, readiness: Readiness) -> Self {
        Self {
            token,
            upstreams: Arc::new(upstreams),
            readiness,
        }
    }
}

pub(super) fn router(gateway: Arc<Gateway>) -> Router {
    let sign_in = login::routes(SignIn {
        token: gateway.token.clone(),
        upstreams: Arc::clone(&gateway.upstreams),
        readiness: gateway.readiness.clone(),
        logins: Logins::default(),
    });
    Router::new()
        .route(
            "/mcp/{server}",
            on(MethodFilter::POST.or(MethodFilter::GET).or(MethodFilter::DELETE), relay),
        )
        // Operational paths: no token, no Host or Origin check, no span. They
        // answer status only, and `?verbose` lists each check as `name pass|fail`.
        .route("/-/readiness", get(readiness))
        .route("/-/liveness", get(liveness))
        .with_state(gateway)
        .merge(sign_in)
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
    if let Err(rejection) = check_origin(&parts.uri, &parts.headers).and_then(|()| match &gateway.token {
        Some(token) => check_bearer(&parts.headers, token),
        None => Ok(()),
    }) {
        return refuse(rejection);
    }
    let Some(open) = gateway.readiness.admit() else {
        return rpc_error(
            StatusCode::SERVICE_UNAVAILABLE,
            &[],
            "the local MCP gateway is shutting down",
        );
    };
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
    let authority = authority(&parts.uri, &parts.headers);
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
                relayed(response, open)
            }
            Err(failure) => {
                record_failure(&tracing::Span::current(), failure.error_type());
                failed(&server, authority.as_ref(), &outgoing.body, &failure)
            }
        }
    }
    .instrument(span)
    .await
}

/// A failure is answered with 502, never with what the upstream said: a 401 or
/// a `WWW-Authenticate` reaching the host would send it into an OAuth flow.
/// The exception is a server that needs a login, where the gateway sends its
/// own challenge so the host can sign in here.
fn failed(server: &str, authority: Option<&Authority>, request_body: &[u8], failure: &UpstreamError) -> Response {
    warn!(
        server,
        error_type = failure.error_type(),
        "request could not be relayed"
    );
    let message = failure.to_string();
    match authority.and_then(|authority| failure.needs_login().then(|| challenge(authority, server)).flatten()) {
        Some(challenge) => {
            let mut response = rpc_error(StatusCode::UNAUTHORIZED, request_body, &message);
            response.headers_mut().insert(WWW_AUTHENTICATE, challenge);
            response
        }
        None => rpc_error(StatusCode::BAD_GATEWAY, request_body, &message),
    }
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
/// The body carries `open`, so shutdown waits for the stream, not just the
/// headers.
fn relayed(upstream: reqwest::Response, open: Open) -> Response {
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
    // This is served from the gateway's origin, where a script could read the
    // sign-in page and post its consent. `insert` drops every upstream value.
    headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    let body = upstream.bytes_stream().map(move |chunk| {
        let _held = &open;
        chunk
    });
    let mut response = Response::new(Body::from_stream(body));
    *response.status_mut() = status;
    *response.headers_mut() = headers;
    response
}

/// Not ready as soon as shutdown begins, so the platform stops sending traffic
/// while open requests drain.
async fn readiness(State(gateway): State<Arc<Gateway>>, RawQuery(query): RawQuery) -> (StatusCode, String) {
    probe(&[("serving", gateway.readiness.is_ready())], query.as_deref())
}

/// Passes while the process can answer at all, including during shutdown.
async fn liveness(RawQuery(query): RawQuery) -> (StatusCode, String) {
    probe(&[("process", true)], query.as_deref())
}

/// 200 when every check passes, else 503. The body is `ok` or `not ready`, or
/// with `?verbose` one `name pass|fail` line per check.
fn probe(checks: &[(&str, bool)], query: Option<&str>) -> (StatusCode, String) {
    let passed = checks.iter().all(|(_, pass)| *pass);
    let status = if passed {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let verbose = query.is_some_and(|query| query.split('&').any(|pair| pair.split('=').next() == Some("verbose")));
    let body = if verbose {
        checks
            .iter()
            .map(|(name, pass)| format!("{name} {}\n", if *pass { "pass" } else { "fail" }))
            .collect()
    } else if passed {
        "ok".to_owned()
    } else {
        "not ready".to_owned()
    };
    (status, body)
}

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;
