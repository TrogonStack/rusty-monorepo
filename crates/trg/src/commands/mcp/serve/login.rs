//! The OAuth endpoints a host signs in through, one authorization server per
//! configured MCP server.
//!
//! Signing in runs the same login `trg mcp auth login` runs, with the user's
//! browser sent to the upstream provider and back through the gateway. The
//! token the host is handed is random and grants nothing: upstream tokens stay
//! in the secrets backend, and `[mcp.serve].token` is still the only thing
//! [`super::guard`] accepts.
//!
//! The user's browser can be navigated here by any web page, so arriving does
//! nothing but ask. The login starts only from a `POST` made by that question's
//! own page, which also asks for the gateway's token when one is configured.

mod authorization;
mod client;
mod documents;
mod pending;

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::{Path, RawQuery, Request, State};
use axum::http::header::{
    HeaderMap, HeaderValue, CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, LOCATION, ORIGIN, REFERRER_POLICY,
    X_FRAME_OPTIONS,
};
use axum::http::uri::Authority;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use reqwest::Url;
use serde_json::Value;
use tracing::warn;

use authorization::{names, AuthorizationRequestError, HostRequest, UpstreamLogin};
use client::{ClientId, LoopbackRedirect};
use documents::{IssuedToken, Refusal, Registration, ResourceMetadata, ServerMetadata};
use pending::{secret, Pending};

use super::constants::{CODE_LIFETIME, LOGIN_LIFETIME, MAX_OAUTH_BODY};
use super::guard::{authority, check_origin, LocalToken};
use super::readiness::{Open, Readiness};
use super::reply::json_response;
use super::upstreams::Upstreams;
use crate::oauth::flow::{begin_authorization, complete_authorization, escape_html, page, Mark, PendingAuthorization};
use crate::oauth::telemetry::{auth_error_type, OAuthHttp};
use crate::oauth::{prepare_credentials_for, Confirmation, Prepared, Reuse};

/// Logins in progress. Held in memory only: a restart forgets them and the
/// host starts over.
pub(super) struct Logins {
    asked: Pending<HostRequest>,
    upstream: Pending<UpstreamLogin>,
    codes: Pending<HostRequest>,
}

impl Default for Logins {
    fn default() -> Self {
        Self {
            asked: Pending::lasting(LOGIN_LIFETIME),
            upstream: Pending::lasting(LOGIN_LIFETIME),
            codes: Pending::lasting(CODE_LIFETIME),
        }
    }
}

/// What signing in reaches of the gateway.
pub(super) struct SignIn {
    pub(super) token: Option<LocalToken>,
    pub(super) upstreams: Arc<Upstreams>,
    pub(super) readiness: Readiness,
    pub(super) logins: Logins,
}

pub(super) fn routes(sign_in: SignIn) -> Router {
    Router::new()
        .route(
            "/.well-known/oauth-protected-resource/mcp/{server}",
            get(resource_metadata),
        )
        .route(
            "/.well-known/oauth-authorization-server/mcp/{server}",
            get(server_metadata),
        )
        .route("/mcp/{server}/oauth/register", post(register))
        .route("/mcp/{server}/oauth/authorize", get(authorize))
        .route("/mcp/{server}/oauth/consent", post(consent))
        .route("/mcp/{server}/oauth/callback", get(callback))
        .route("/mcp/{server}/oauth/token", post(token))
        .with_state(Arc::new(sign_in))
}

/// The `WWW-Authenticate` value that starts a host's discovery.
pub(super) fn challenge(authority: &Authority, server: &str) -> Option<HeaderValue> {
    let metadata = Site::new(authority, server)?.url(&[".well-known", "oauth-protected-resource", "mcp", server]);
    HeaderValue::from_str(&format!("Bearer resource_metadata=\"{metadata}\"")).ok()
}

/// One server's addresses, under the name the request reached the gateway by.
struct Site {
    origin: Url,
    server: String,
}

impl Site {
    fn new(authority: &Authority, server: &str) -> Option<Self> {
        let port = authority.port_u16().map(|port| format!(":{port}")).unwrap_or_default();
        Some(Self {
            origin: Url::parse(&format!("http://{}{port}", authority.host())).ok()?,
            server: server.to_owned(),
        })
    }

    fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.origin.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.clear().extend(segments);
        }
        url
    }

    /// The MCP endpoint, which is also this server's OAuth issuer.
    fn resource(&self) -> Url {
        self.url(&["mcp", &self.server])
    }

    fn endpoint(&self, name: &str) -> Url {
        self.url(&["mcp", &self.server, "oauth", name])
    }

    fn is_own_origin(&self, headers: &HeaderMap) -> bool {
        headers
            .get(ORIGIN)
            .and_then(|origin| origin.to_str().ok())
            .is_some_and(|origin| origin == self.origin.origin().ascii_serialization())
    }
}

/// The same gate every route here passes: a loopback `Host` and `Origin`, a
/// gateway that is not shutting down, and a server the config declares.
///
/// Shutdown waits for as long as the handler holds the [`Open`].
#[allow(clippy::result_large_err)]
fn admit(gateway: &SignIn, server: &str, request: &Request) -> Result<(Site, Open), Response> {
    if check_origin(request.uri(), request.headers()).is_err() {
        return Err(refusal(StatusCode::FORBIDDEN, "access_denied"));
    }
    let Some(open) = gateway.readiness.admit() else {
        return Err(refusal(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable"));
    };
    authority(request.uri(), request.headers())
        .filter(|_| gateway.upstreams.declares(server))
        .and_then(|authority| Site::new(&authority, server))
        .map(|site| (site, open))
        .ok_or_else(|| refusal(StatusCode::NOT_FOUND, "invalid_request"))
}

fn refusal(status: StatusCode, error: &str) -> Response {
    uncached(json_response(status, &Refusal { error }))
}

fn uncached(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn resource_metadata(
    State(gateway): State<Arc<SignIn>>,
    Path(server): Path<String>,
    request: Request,
) -> Response {
    match admit(&gateway, &server, &request) {
        Ok((site, _open)) => json_response(
            StatusCode::OK,
            &ResourceMetadata {
                resource: site.resource().as_str(),
                authorization_servers: [site.resource().as_str()],
                bearer_methods_supported: ["header"],
            },
        ),
        Err(refused) => refused,
    }
}

async fn server_metadata(State(gateway): State<Arc<SignIn>>, Path(server): Path<String>, request: Request) -> Response {
    match admit(&gateway, &server, &request) {
        Ok((site, _open)) => json_response(
            StatusCode::OK,
            &ServerMetadata {
                issuer: site.resource().as_str(),
                authorization_endpoint: site.endpoint("authorize").as_str(),
                token_endpoint: site.endpoint("token").as_str(),
                registration_endpoint: site.endpoint("register").as_str(),
                response_types_supported: ["code"],
                grant_types_supported: ["authorization_code"],
                code_challenge_methods_supported: ["S256"],
                token_endpoint_auth_methods_supported: ["none"],
                authorization_response_iss_parameter_supported: true,
            },
        ),
        Err(refused) => refused,
    }
}

async fn register(State(gateway): State<Arc<SignIn>>, Path(server): Path<String>, request: Request) -> Response {
    let _open = match admit(&gateway, &server, &request) {
        Ok((_, open)) => open,
        Err(refused) => return refused,
    };
    let body = read(request.into_body()).await;
    let redirects = serde_json::from_slice::<Value>(&body).ok().and_then(|body| {
        body.get("redirect_uris")?
            .as_array()?
            .iter()
            .map(|uri| uri.as_str().and_then(LoopbackRedirect::parse))
            .collect::<Option<Vec<_>>>()
    });
    let Some((client_id, redirects)) = redirects.and_then(|redirects| ClientId::register(redirects).ok()) else {
        return refusal(StatusCode::BAD_REQUEST, "invalid_redirect_uri");
    };
    uncached(json_response(
        StatusCode::CREATED,
        &Registration {
            client_id: client_id.as_str(),
            redirect_uris: redirects.iter().map(LoopbackRedirect::as_str).collect(),
            grant_types: ["authorization_code"],
            response_types: ["code"],
            token_endpoint_auth_method: "none",
        },
    ))
}

/// Asks the user whether to sign in. Changes nothing outside this process.
async fn authorize(
    State(gateway): State<Arc<SignIn>>,
    Path(server): Path<String>,
    RawQuery(query): RawQuery,
    request: Request,
) -> Response {
    let (site, _open) = match admit(&gateway, &server, &request) {
        Ok(admitted) => admitted,
        Err(refused) => return refused,
    };
    let params = params(query.as_deref().unwrap_or_default());
    let asked = match HostRequest::parse(&params, &server, &site.resource()) {
        Ok(asked) => asked,
        // Never a redirect: until the request is known to be a registered
        // client's, the address it names is not one to send anybody to.
        Err(error @ AuthorizationRequestError::Unregistered) => {
            return failure_page(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Err(AuthorizationRequestError::Refused {
            redirect,
            state,
            reason,
        }) => {
            let error = ("error", reason.code());
            return see_other(redirect.answer(&site.resource(), state.as_deref(), error).as_str());
        }
    };
    let destination = escape_html(&asked.redirect.authority());
    let Some(ticket) = gateway.logins.asked.insert(asked) else {
        return failure_page(StatusCode::SERVICE_UNAVAILABLE, "Try again.");
    };
    let address_row = gateway
        .upstreams
        .displayable_authority(&server)
        .map(|authority| format!("<dt>Address</dt><dd>{}</dd>", escape_html(&authority)))
        .unwrap_or_default();
    let token_field = if gateway.token.is_some() {
        "<label>Gateway token<input type=\"password\" name=\"gateway_token\" required autocomplete=\"off\"></label>"
    } else {
        ""
    };
    let name = escape_html(&server);
    html(
        StatusCode::OK,
        &page(
            &format!("Sign in to {name}"),
            None,
            "Sign in to MCP server",
            &format!(
                "<dl><dt>Server</dt><dd><code>{name}</code></dd>{address_row}<dt>Requested by</dt><dd>{destination}</dd></dl>\n\
                 <form method=\"post\" action=\"{}\">\
                 <input type=\"hidden\" name=\"ticket\" value=\"{}\">{token_field}\
                 <button type=\"submit\">Continue to sign in</button></form>\n\
                 <p class=\"note\">If this browser is already signed in to the service, it may approve \
                 without asking. Check that the right account is open first.</p>\n\
                 <p class=\"note\">Didn't start this? Close this tab and nothing changes.</p>",
                escape_html(site.endpoint("consent").path()),
                escape_html(&ticket),
            ),
        ),
    )
}

/// The user said yes: run the upstream login, or skip it when the stored
/// credential already works.
async fn consent(State(gateway): State<Arc<SignIn>>, Path(server): Path<String>, request: Request) -> Response {
    let (site, _open) = match admit(&gateway, &server, &request) {
        Ok(admitted) => admitted,
        Err(refused) => return refused,
    };
    if !site.is_own_origin(request.headers()) {
        return failure_page(
            StatusCode::FORBIDDEN,
            "This form was not sent by the gateway's own page.",
        );
    }
    let body = read(request.into_body()).await;
    let form = params(&String::from_utf8_lossy(&body));
    let Some(asked) = form
        .get("ticket")
        .and_then(|ticket| gateway.logins.asked.take(ticket))
        .filter(|asked| asked.server == server)
    else {
        return failure_page(
            StatusCode::BAD_REQUEST,
            "This page has expired. Start again from your MCP client.",
        );
    };
    if let Some(token) = &gateway.token {
        if !form
            .get("gateway_token")
            .is_some_and(|presented| token.accepts(presented))
        {
            return failure_page(StatusCode::FORBIDDEN, "That is not the gateway token.");
        }
    }
    match begin(&gateway, &site, &server).await {
        Ok(Some((pending, confirmation))) => {
            let location = pending.session.get_authorization_url().to_owned();
            let login = UpstreamLogin {
                asked,
                session: pending.session,
                confirmation,
            };
            if !gateway.logins.upstream.insert_as(pending.state, login) {
                return failure_page(StatusCode::SERVICE_UNAVAILABLE, "Try again.");
            }
            see_other(&location)
        }
        Ok(None) => grant(&gateway, &site, asked).await,
        Err(error_type) => {
            warn!(server, error_type, "host login could not start");
            see_other(asked.error(&site.resource(), "server_error").as_str())
        }
    }
}

/// Starts the login `trg mcp auth login` would run, to come back through the
/// gateway. `None` when there is nothing to sign in to.
///
/// The stored credential is replaced even when it looks usable: a host asks
/// only once it was refused, and a grant the provider revoked early still
/// reads as unexpired.
async fn begin(
    gateway: &SignIn,
    site: &Site,
    server: &str,
) -> Result<Option<(PendingAuthorization, Box<Confirmation>)>, &'static str> {
    let ctx = gateway
        .upstreams
        .context(server)
        .await
        .map_err(|error| error.error_type())?;
    let http = OAuthHttp::traced().map_err(|error| auth_error_type(&error))?;
    let prepared = prepare_credentials_for(
        ctx.endpoint().map_err(|error| error.error_type())?,
        server,
        &ctx.backend,
        &ctx.cred_path,
        ctx.fallback.as_ref(),
        Reuse::Replace,
        &http,
    )
    .await
    .map_err(|error| error.error_type())?;
    match prepared {
        Prepared::Ready(_) => Ok(None),
        Prepared::Login { manager, confirmation } => {
            let callback = site.endpoint("callback");
            let pending = begin_authorization(*manager, server, callback.as_str(), &[])
                .await
                .map_err(|error| error.error_type())?;
            Ok(Some((pending, confirmation)))
        }
    }
}

/// The upstream provider's answer.
async fn callback(
    State(gateway): State<Arc<SignIn>>,
    Path(server): Path<String>,
    RawQuery(query): RawQuery,
    request: Request,
) -> Response {
    let (site, _open) = match admit(&gateway, &server, &request) {
        Ok(admitted) => admitted,
        Err(refused) => return refused,
    };
    let answer = params(query.as_deref().unwrap_or_default());
    let Some((state, login)) = answer
        .get("state")
        .and_then(|state| Some((state, gateway.logins.upstream.take(state)?)))
        .filter(|(_, login)| login.asked.server == server)
    else {
        return failure_page(
            StatusCode::BAD_REQUEST,
            "No login is waiting for this answer. Start again from your MCP client.",
        );
    };
    let UpstreamLogin {
        asked,
        session,
        confirmation,
    } = login;
    let Some(code) = answer.get("code").filter(|_| !answer.contains_key("error")) else {
        warn!(
            server,
            error_type = "provider_error",
            "the provider refused the host login"
        );
        return see_other(asked.error(&site.resource(), "access_denied").as_str());
    };
    let finished =
        match complete_authorization(&session, &server, code, state, answer.get("iss").map(String::as_str)).await {
            Ok(_) => confirmation
                .confirm()
                .await
                .map(|_| ())
                .map_err(|error| error.error_type()),
            Err(error) => Err(error.error_type()),
        };
    match finished {
        Ok(()) => grant(&gateway, &site, asked).await,
        Err(error_type) => {
            warn!(server, error_type, "host login failed");
            see_other(asked.error(&site.resource(), "server_error").as_str())
        }
    }
}

/// Sends the browser back to the host with a code.
async fn grant(gateway: &SignIn, site: &Site, asked: HostRequest) -> Response {
    gateway.upstreams.forget(&asked.server).await;
    let redirect = asked.redirect.clone();
    let state = asked.state.clone();
    match gateway.logins.codes.insert(asked) {
        Some(code) => see_other(
            redirect
                .answer(&site.resource(), state.as_deref(), ("code", &code))
                .as_str(),
        ),
        None => failure_page(StatusCode::SERVICE_UNAVAILABLE, "Try again."),
    }
}

/// Redeems a code. The token answers the host's protocol and nothing else: it
/// is not kept, because no request is let in or turned away by it.
async fn token(State(gateway): State<Arc<SignIn>>, Path(server): Path<String>, request: Request) -> Response {
    let (site, _open) = match admit(&gateway, &server, &request) {
        Ok(admitted) => admitted,
        Err(refused) => return refused,
    };
    let body = read(request.into_body()).await;
    let form = params(&String::from_utf8_lossy(&body));
    let get = |name: &str| form.get(name).map(String::as_str);
    match get("grant_type") {
        Some("authorization_code") => {}
        // Nothing issued here can be refreshed: the host signs in again.
        Some("refresh_token") => return refusal(StatusCode::BAD_REQUEST, "invalid_grant"),
        _ => return refusal(StatusCode::BAD_REQUEST, "unsupported_grant_type"),
    }
    // Taking the code first spends it, whatever the rest of the request says.
    let proven = get("code")
        .and_then(|code| gateway.logins.codes.take(code))
        .is_some_and(|issued| {
            issued.server == server
                && get("client_id") == Some(issued.client_id.as_str())
                && get("redirect_uri") == Some(issued.redirect.as_str())
                && get("code_verifier").is_some_and(|verifier| issued.challenge.is_met_by(verifier))
                && get("resource").is_none_or(|named| names(named, &site.resource()))
        });
    if !proven {
        return refusal(StatusCode::BAD_REQUEST, "invalid_grant");
    }
    uncached(json_response(
        StatusCode::OK,
        &IssuedToken {
            access_token: secret(),
            token_type: "Bearer",
        },
    ))
}

async fn read(body: Body) -> Vec<u8> {
    to_bytes(body, MAX_OAUTH_BODY)
        .await
        .map(|bytes| bytes.to_vec())
        .unwrap_or_default()
}

/// A query string or a form body, which share one encoding.
fn params(encoded: &str) -> HashMap<String, String> {
    let Ok(mut url) = Url::parse("http://form.invalid") else {
        return HashMap::new();
    };
    url.set_query(Some(encoded));
    url.query_pairs().into_owned().collect()
}

fn see_other(location: &str) -> Response {
    match HeaderValue::from_str(location) {
        Ok(location) => uncached((StatusCode::SEE_OTHER, [(LOCATION, location)]).into_response()),
        Err(_) => failure_page(StatusCode::INTERNAL_SERVER_ERROR, "The redirect could not be written."),
    }
}

/// A page no other page can frame, so its button cannot be clicked through
/// somebody else's.
fn html(status: StatusCode, markup: &str) -> Response {
    uncached(
        (
            status,
            [
                (CONTENT_TYPE, "text/html; charset=utf-8"),
                (
                    CONTENT_SECURITY_POLICY,
                    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'",
                ),
                (X_FRAME_OPTIONS, "DENY"),
                // `no-referrer` would turn the form's own `Origin` into `null`.
                (REFERRER_POLICY, "same-origin"),
            ],
            markup.to_owned(),
        )
            .into_response(),
    )
}

fn failure_page(status: StatusCode, reason: &str) -> Response {
    html(
        status,
        &page(
            "Sign in failed",
            Some(Mark::Bad),
            "Sign in failed",
            &format!("<p>{}</p>", escape_html(reason)),
        ),
    )
}

#[cfg(test)]
#[path = "login_tests.rs"]
mod tests;
