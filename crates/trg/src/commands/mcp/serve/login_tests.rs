use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use axum::extract::{RawQuery, State};
use axum::http::header::{HeaderMap, AUTHORIZATION, CONTENT_TYPE, LOCATION, WWW_AUTHENTICATE};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use futures_util::FutureExt as _;
use reqwest::Url;
use rmcp::transport::auth::{AuthorizationManager, AuthorizationRequest, AuthorizationSession};
use secrecy::SecretString;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tokio::net::TcpListener;
use tokio::sync::Notify;

use crate::commands::mcp::serve::gateway::{router, Gateway};
use crate::commands::mcp::serve::guard::LocalToken;
use crate::commands::mcp::serve::readiness::Readiness;
use crate::commands::mcp::serve::upstreams::tests::Wired;
use crate::commands::mcp::serve::upstreams::Upstreams;
use crate::secrets::fake::FakeBackend;
use crate::secrets::{Backend, SecretPath};

const LOCAL: &str = "local-gateway-token";
const UPSTREAM_ACCESS: &str = "upstream-access-secret";
const UPSTREAM_REFRESH: &str = "upstream-refresh-secret";
const HOST_CALLBACK: &str = "http://localhost:54545/callback";
const VERIFIER: &str = "host-verifier-host-verifier-host-verifier-0123";

/// An OAuth-protected MCP server and the authorization server in front of it.
#[derive(Clone, Default)]
struct Provider {
    base: Arc<std::sync::OnceLock<String>>,
    registrations: Arc<AtomicUsize>,
    open: Arc<AtomicBool>,
    refuses_consent: Arc<AtomicBool>,
    register_gate: Arc<Gate>,
    token_gate: Arc<Gate>,
}

/// Lets a test stop an upstream step halfway, and know that it has.
#[derive(Default)]
struct Gate {
    held: AtomicBool,
    entered: Notify,
    release: Notify,
}

impl Gate {
    fn hold(&self) {
        self.held.store(true, Ordering::SeqCst);
    }

    async fn pass(&self) {
        if self.held.load(Ordering::SeqCst) {
            self.entered.notify_one();
            self.release.notified().await;
        }
    }
}

impl Provider {
    fn base(&self) -> &str {
        self.base.get().expect("base")
    }
}

fn json_body(status: StatusCode, body: Value) -> Response {
    (status, [(CONTENT_TYPE, "application/json")], body.to_string()).into_response()
}

async fn mcp(State(provider): State<Provider>, headers: HeaderMap) -> Response {
    let bearer = headers.get(AUTHORIZATION).and_then(|value| value.to_str().ok());
    if provider.open.load(Ordering::SeqCst) || bearer == Some(&format!("Bearer {UPSTREAM_ACCESS}")) {
        return ([(CONTENT_TYPE, "application/json")], r#"{"result":"in"}"#).into_response();
    }
    StatusCode::UNAUTHORIZED.into_response()
}

async fn resource_metadata(State(provider): State<Provider>) -> Response {
    if provider.open.load(Ordering::SeqCst) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let base = provider.base();
    json_body(
        StatusCode::OK,
        json!({ "resource": format!("{base}/mcp"), "authorization_servers": [base] }),
    )
}

async fn server_metadata(State(provider): State<Provider>) -> Response {
    if provider.open.load(Ordering::SeqCst) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let base = provider.base();
    let body = json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/authorize"),
        "token_endpoint": format!("{base}/token"),
        "registration_endpoint": format!("{base}/register"),
        "response_types_supported": ["code"],
        "code_challenge_methods_supported": ["S256"],
    });
    json_body(StatusCode::OK, body)
}

async fn upstream_register(State(provider): State<Provider>, body: String) -> Response {
    let body: Value = serde_json::from_str(&body).expect("registration");
    provider.registrations.fetch_add(1, Ordering::SeqCst);
    provider.register_gate.pass().await;
    json_body(
        StatusCode::CREATED,
        json!({ "client_id": "upstream-client", "redirect_uris": body["redirect_uris"] }),
    )
}

async fn upstream_authorize(State(provider): State<Provider>, RawQuery(query): RawQuery) -> Response {
    let mut url = Url::parse("http://query.invalid").expect("url");
    url.set_query(query.as_deref());
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    let mut back = Url::parse(&query["redirect_uri"]).expect("redirect");
    if provider.refuses_consent.load(Ordering::SeqCst) {
        back.query_pairs_mut().append_pair("error", "access_denied");
    } else {
        back.query_pairs_mut().append_pair("code", "upstream-code");
    }
    back.query_pairs_mut().append_pair("state", &query["state"]);
    (StatusCode::FOUND, [(LOCATION, back.to_string())]).into_response()
}

async fn upstream_token(State(provider): State<Provider>, body: String) -> Response {
    provider.token_gate.pass().await;
    if body.contains("grant_type=refresh_token") {
        return json_body(StatusCode::BAD_REQUEST, json!({ "error": "invalid_grant" }));
    }
    let body = json!({
        "access_token": UPSTREAM_ACCESS,
        "refresh_token": UPSTREAM_REFRESH,
        "token_type": "bearer",
        "expires_in": 3600,
    });
    json_body(StatusCode::OK, body)
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_task_handle,
        reason = "the server lives as long as the test process and is never joined"
    )
)]
fn spawn(listener: TcpListener, app: Router) {
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
}

async fn listen() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    (listener, base)
}

async fn provider() -> Provider {
    let provider = Provider::default();
    let app = Router::new()
        .route("/mcp", post(mcp))
        .route("/.well-known/oauth-protected-resource/mcp", get(resource_metadata))
        .route("/.well-known/oauth-authorization-server", get(server_metadata))
        .route("/register", post(upstream_register))
        .route("/authorize", get(upstream_authorize))
        .route("/token", post(upstream_token))
        .with_state(provider.clone());
    let (listener, base) = listen().await;
    provider.base.set(base).expect("unset");
    spawn(listener, app);
    provider
}

async fn seed_expired(backend: &Backend, path: &SecretPath) {
    seed(backend, path, 1).await;
}

/// A grant the provider no longer honors, valid on paper for `expires_in`.
async fn seed(backend: &Backend, path: &SecretPath, expires_in: u64) {
    let raw = format!(
        r#"{{"client_id":"upstream-client","token_response":{{"access_token":"dead","token_type":"bearer","expires_in":{expires_in},"refresh_token":"dead-refresh"}},"granted_scopes":[],"token_received_at":{}}}"#,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_secs()
            - 10
    );
    let mut map = crate::secrets::SecretMap::new();
    map.insert(
        crate::secrets::SecretKey::parse(crate::oauth::store::CREDENTIALS_KEY).expect("key"),
        SecretString::from(raw),
    );
    backend.set(path, &map).await.expect("seed");
}

struct Harness {
    provider: Provider,
    backend: Backend,
    path: SecretPath,
    gateway: String,
    readiness: Readiness,
    http: reqwest::Client,
}

async fn start_gateway(
    url: String,
    backend: Backend,
    path: SecretPath,
    token: Option<&str>,
    readiness: Readiness,
) -> String {
    let wired = Wired { url, backend, path };
    let gateway = Arc::new(Gateway::new(
        token.map(|token| LocalToken::new(&SecretString::from(token.to_owned()))),
        Upstreams::wired([("remote".to_owned(), wired)]),
        readiness,
    ));
    let (listener, base) = listen().await;
    spawn(listener, router(gateway));
    base
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

fn location(response: &reqwest::Response) -> Url {
    Url::parse(response.headers()[LOCATION].to_str().expect("ascii")).expect("url")
}

fn param(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn hidden<'a>(page: &'a str, name: &str) -> &'a str {
    let after = page
        .split_once(&format!("name=\"{name}\" value=\""))
        .unwrap_or_else(|| panic!("no `{name}` in {page}"))
        .1;
    after.split_once('"').expect("closing quote").0
}

impl Harness {
    async fn start() -> Self {
        Self::start_with(None).await
    }

    async fn start_with(token: Option<&str>) -> Self {
        let provider = provider().await;
        let backend = Backend::Fake(FakeBackend::new());
        let path = SecretPath::parse("mcp/remote").expect("path");
        let readiness = Readiness::new();
        let gateway = start_gateway(
            format!("{}/mcp", provider.base()),
            backend.clone(),
            path.clone(),
            token,
            readiness.clone(),
        )
        .await;
        Self {
            readiness,
            provider,
            backend,
            path,
            gateway,
            http: client(),
        }
    }

    async fn call(&self, bearer: Option<&str>) -> reqwest::Response {
        let mut request = self
            .http
            .post(format!("{}/mcp/remote", self.gateway))
            .body(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
        if let Some(bearer) = bearer {
            request = request.bearer_auth(bearer);
        }
        request.send().await.expect("send")
    }

    async fn register(&self, redirect: &str) -> reqwest::Response {
        self.http
            .post(format!("{}/mcp/remote/oauth/register", self.gateway))
            .header(CONTENT_TYPE, "application/json")
            .body(json!({ "client_name": "host", "redirect_uris": [redirect] }).to_string())
            .send()
            .await
            .expect("send")
    }

    async fn client_id(&self) -> String {
        let response = self.register(HOST_CALLBACK).await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let body: Value = response.json().await.expect("json");
        body["client_id"].as_str().expect("client_id").to_owned()
    }

    fn authorize_url(&self, client_id: &str) -> Url {
        let mut url = Url::parse(&format!("{}/mcp/remote/oauth/authorize", self.gateway)).expect("url");
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", HOST_CALLBACK)
            .append_pair("state", "host state&=")
            .append_pair("code_challenge", &challenge_for(VERIFIER))
            .append_pair("code_challenge_method", "S256")
            .append_pair("resource", &format!("{}/mcp/remote", self.gateway));
        url
    }

    /// The consent page's one-time ticket.
    async fn ticket(&self, client_id: &str) -> String {
        let response = self.http.get(self.authorize_url(client_id)).send().await.expect("send");
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers()["content-security-policy"]
            .to_str()
            .expect("ascii")
            .contains("frame-ancestors 'none'"));
        let page = response.text().await.expect("page");
        assert!(page.contains("localhost:54545"), "{page}");
        hidden(&page, "ticket").to_owned()
    }

    async fn consent(&self, form: &[(&str, &str)], origin: Option<&str>) -> reqwest::Response {
        let mut body = Url::parse("http://form.invalid").expect("url");
        body.query_pairs_mut().extend_pairs(form);
        let mut request = self
            .http
            .post(format!("{}/mcp/remote/oauth/consent", self.gateway))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body.query().unwrap_or_default().to_owned());
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        request.send().await.expect("send")
    }

    /// Follows the browser from the consent button to the host's callback.
    async fn browse(&self, consented: reqwest::Response) -> Url {
        assert_eq!(consented.status(), StatusCode::SEE_OTHER);
        let next = location(&consented);
        if next.as_str().starts_with("http://localhost:54545/") {
            return next;
        }
        assert!(next.as_str().starts_with(self.provider.base()), "{next}");
        let at_provider = self.http.get(next).send().await.expect("send");
        let back = location(&at_provider);
        assert!(back.as_str().starts_with(&self.gateway), "{back}");
        let finished = self.http.get(back).send().await.expect("send");
        assert_eq!(finished.status(), StatusCode::SEE_OTHER);
        location(&finished)
    }

    async fn code(&self, client_id: &str) -> String {
        let ticket = self.ticket(client_id).await;
        let consented = self.consent(&[("ticket", &ticket)], Some(&self.gateway)).await;
        let callback = self.browse(consented).await;
        param(&callback, "code").expect("code")
    }

    async fn exchange(&self, client_id: &str, code: &str, verifier: &str, redirect: &str) -> reqwest::Response {
        let mut body = Url::parse("http://form.invalid").expect("url");
        body.query_pairs_mut()
            .append_pair("grant_type", "authorization_code")
            .append_pair("client_id", client_id)
            .append_pair("code", code)
            .append_pair("code_verifier", verifier)
            .append_pair("redirect_uri", redirect);
        self.http
            .post(format!("{}/mcp/remote/oauth/token", self.gateway))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body.query().expect("query").to_owned())
            .send()
            .await
            .expect("send")
    }

    async fn host_token(&self) -> String {
        let client_id = self.client_id().await;
        let code = self.code(&client_id).await;
        let response = self.exchange(&client_id, &code, VERIFIER, HOST_CALLBACK).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let body = response.text().await.expect("body");
        assert!(
            !body.contains(UPSTREAM_ACCESS) && !body.contains(UPSTREAM_REFRESH),
            "{body}"
        );
        let body: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(body["token_type"], "Bearer");
        body["access_token"].as_str().expect("token").to_owned()
    }
}

#[tokio::test]
async fn a_server_needing_a_login_challenges_the_host() {
    let harness = Harness::start().await;
    seed_expired(&harness.backend, &harness.path).await;

    let response = harness.call(None).await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers()[WWW_AUTHENTICATE],
        format!(
            "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp/remote\"",
            harness.gateway
        )
        .as_str()
    );
    let body: Value = response.json().await.expect("json");
    assert_eq!(body["id"], 1);
    let message = body["error"]["message"].as_str().expect("message");
    assert!(message.contains("trg mcp auth login --server remote"), "{message}");
}

#[tokio::test]
async fn a_server_never_logged_in_to_challenges_the_host() {
    let harness = Harness::start().await;

    let response = harness.call(None).await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers().contains_key(WWW_AUTHENTICATE));
}

#[tokio::test]
async fn the_metadata_describes_the_gateway_as_its_own_authorization_server() {
    let harness = Harness::start().await;
    let issuer = format!("{}/mcp/remote", harness.gateway);
    let get = |path: &str| harness.http.get(format!("{}{path}", harness.gateway)).send();

    let resource: Value = get("/.well-known/oauth-protected-resource/mcp/remote")
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    let server: Value = get("/.well-known/oauth-authorization-server/mcp/remote")
        .await
        .expect("send")
        .json()
        .await
        .expect("json");

    assert_eq!(resource["resource"], issuer.as_str());
    assert_eq!(resource["authorization_servers"], json!([issuer]));
    assert_eq!(server["issuer"], issuer.as_str());
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(server["authorization_response_iss_parameter_supported"], true);
    assert_eq!(
        server["registration_endpoint"],
        format!("{issuer}/oauth/register").as_str()
    );

    for path in [
        "/.well-known/oauth-protected-resource/mcp/nope",
        "/.well-known/oauth-authorization-server/mcp/nope",
    ] {
        assert_eq!(get(path).await.expect("send").status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn a_host_signs_in_and_reaches_the_server() {
    let harness = Harness::start().await;
    seed_expired(&harness.backend, &harness.path).await;
    assert_eq!(harness.call(None).await.status(), StatusCode::UNAUTHORIZED);

    let client_id = harness.client_id().await;
    let ticket = harness.ticket(&client_id).await;
    let consented = harness.consent(&[("ticket", &ticket)], Some(&harness.gateway)).await;
    let callback = harness.browse(consented).await;

    assert_eq!(param(&callback, "state").as_deref(), Some("host state&="));
    assert_eq!(param(&callback, "iss"), Some(format!("{}/mcp/remote", harness.gateway)));
    let code = param(&callback, "code").expect("code");
    let token: Value = harness
        .exchange(&client_id, &code, VERIFIER, HOST_CALLBACK)
        .await
        .json()
        .await
        .expect("json");
    let token = token["access_token"].as_str().expect("token");
    assert_ne!(token, UPSTREAM_ACCESS);

    let response = harness.call(Some(token)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.expect("body"), r#"{"result":"in"}"#);
}

#[tokio::test]
async fn signing_in_replaces_a_grant_revoked_before_it_expired() {
    let harness = Harness::start().await;
    seed(&harness.backend, &harness.path, u64::from(u32::MAX)).await;
    assert_eq!(harness.call(None).await.status(), StatusCode::UNAUTHORIZED);

    harness.host_token().await;

    assert_eq!(harness.call(None).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_restarted_gateway_accepts_the_old_token_and_registration() {
    let harness = Harness::start().await;
    let client_id = harness.client_id().await;
    let token = harness.host_token().await;

    let restarted = Harness {
        gateway: start_gateway(
            format!("{}/mcp", harness.provider.base()),
            harness.backend.clone(),
            harness.path.clone(),
            None,
            Readiness::new(),
        )
        .await,
        readiness: Readiness::new(),
        provider: harness.provider.clone(),
        backend: harness.backend.clone(),
        path: harness.path.clone(),
        http: client(),
    };
    assert_eq!(restarted.call(Some(&token)).await.status(), StatusCode::OK);

    // And when the credential dies, the registration the host kept still works.
    seed_expired(&restarted.backend, &restarted.path).await;
    let again = Harness {
        gateway: start_gateway(
            format!("{}/mcp", harness.provider.base()),
            harness.backend.clone(),
            harness.path.clone(),
            None,
            Readiness::new(),
        )
        .await,
        ..restarted
    };
    assert_eq!(again.call(Some(&token)).await.status(), StatusCode::UNAUTHORIZED);
    again.ticket(&client_id).await;
}

#[tokio::test]
async fn a_healthy_or_open_server_needs_no_token_from_the_host() {
    let harness = Harness::start().await;
    harness.provider.open.store(true, Ordering::SeqCst);

    let response = harness.call(None).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(WWW_AUTHENTICATE).is_none());
}

#[tokio::test]
async fn a_server_that_cannot_be_reached_is_not_a_login_problem() {
    let (listener, base) = listen().await;
    drop(listener);
    let gateway = start_gateway(
        format!("{base}/mcp"),
        Backend::Fake(FakeBackend::new()),
        SecretPath::parse("mcp/remote").expect("path"),
        None,
        Readiness::new(),
    )
    .await;

    let response = client()
        .post(format!("{gateway}/mcp/remote"))
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert!(response.headers().get(WWW_AUTHENTICATE).is_none());
}

#[tokio::test]
async fn only_loopback_redirects_can_be_registered() {
    let harness = Harness::start().await;

    for redirect in [
        "https://evil.example/callback",
        "http://evil.example/callback",
        "http://127.0.0.1.evil.example/callback",
        "http://localhost@evil.example/callback",
        "https://localhost/callback",
        "http://localhost/callback#fragment",
        "cursor://callback",
        "http://localhost/call\r\nback",
    ] {
        assert_eq!(
            harness.register(redirect).await.status(),
            StatusCode::BAD_REQUEST,
            "{redirect}"
        );
    }
    for redirect in ["http://127.0.0.1:1/cb", "http://[::1]:1/cb", HOST_CALLBACK] {
        assert_eq!(
            harness.register(redirect).await.status(),
            StatusCode::CREATED,
            "{redirect}"
        );
    }
}

/// `url` with one query parameter replaced, or removed.
fn replaced(url: &Url, name: &str, value: Option<&str>) -> Url {
    let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    let mut url = url.clone();
    url.query_pairs_mut().clear();
    for (key, old) in pairs {
        if key != name {
            url.query_pairs_mut().append_pair(&key, &old);
        } else if let Some(value) = value {
            url.query_pairs_mut().append_pair(&key, value);
        }
    }
    url
}

#[tokio::test]
async fn an_authorization_request_that_is_not_exactly_registered_never_redirects() {
    let harness = Harness::start().await;
    let client_id = harness.client_id().await;
    let forged = URL_SAFE_NO_PAD.encode(r#"["https://evil.example/cb"]"#);
    let good = harness.authorize_url(&client_id);
    let replaced = |name: &str, value: Option<&str>| replaced(&good, name, value);

    for url in [
        replaced("redirect_uri", Some("http://localhost:54546/callback")),
        replaced("redirect_uri", Some("http://localhost:54545/callback/")),
        replaced("redirect_uri", Some("https://evil.example/cb")),
        replaced("client_id", Some(&forged)),
        replaced("client_id", Some("unknown")),
        replaced("redirect_uri", None),
        replaced("client_id", None),
    ] {
        // Nothing else wrong with the request earns it a redirect either.
        let mut also_wrong = url.clone();
        also_wrong
            .query_pairs_mut()
            .append_pair("resource", "https://other.example/mcp");
        for url in [url, also_wrong] {
            let response = harness.http.get(url.clone()).send().await.expect("send");
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{url}");
            assert!(response.headers().get(LOCATION).is_none(), "{url}");
        }
    }
}

#[tokio::test]
async fn a_web_page_cannot_start_a_login() {
    let harness = Harness::start().await;
    let client_id = harness.client_id().await;

    // A page can navigate here, which only shows the question.
    let ticket = harness.ticket(&client_id).await;
    assert_eq!(harness.provider.registrations.load(Ordering::SeqCst), 0);

    for origin in [
        None,
        Some("https://evil.example"),
        Some("http://localhost:3000"),
        Some("null"),
    ] {
        let response = harness.consent(&[("ticket", &ticket)], origin).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin:?}");
    }
    let guessed = harness.consent(&[("ticket", "guess")], Some(&harness.gateway)).await;
    assert_eq!(guessed.status(), StatusCode::BAD_REQUEST);
    let rebound = harness
        .http
        .get(harness.authorize_url(&client_id))
        .header("host", "rebind.example")
        .send()
        .await
        .expect("send");
    assert_eq!(rebound.status(), StatusCode::FORBIDDEN);
    let fetched = harness
        .http
        .post(format!("{}/mcp/remote/oauth/register", harness.gateway))
        .header("origin", "https://evil.example")
        .body("{}")
        .send()
        .await
        .expect("send");
    assert_eq!(fetched.status(), StatusCode::FORBIDDEN);
    assert_eq!(harness.provider.registrations.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn the_page_that_asks_does_not_look_like_a_finished_login() {
    let harness = Harness::start().await;
    let url = harness.authorize_url(&harness.client_id().await);

    let page = harness
        .http
        .get(url)
        .send()
        .await
        .expect("send")
        .text()
        .await
        .expect("page");

    assert!(!page.contains("<svg"), "{page}");
    assert!(page.contains("<dt>Server</dt><dd><code>remote</code></dd>"), "{page}");
    let address = harness.provider.base().trim_start_matches("http://");
    assert!(page.contains(&format!("<dt>Address</dt><dd>{address}</dd>")), "{page}");
}

#[tokio::test]
async fn a_consent_ticket_is_used_once() {
    let harness = Harness::start().await;
    let ticket = harness.ticket(&harness.client_id().await).await;

    let first = harness.consent(&[("ticket", &ticket)], Some(&harness.gateway)).await;
    let second = harness.consent(&[("ticket", &ticket)], Some(&harness.gateway)).await;

    assert_eq!(first.status(), StatusCode::SEE_OTHER);
    assert_eq!(second.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_upstream_callback_nobody_asked_for_is_refused() {
    let harness = Harness::start().await;

    let response = harness
        .http
        .get(format!(
            "{}/mcp/remote/oauth/callback?code=stolen&state=guess",
            harness.gateway
        ))
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(response.headers().get(LOCATION).is_none());
}

#[tokio::test]
async fn a_refused_upstream_login_is_reported_to_the_host() {
    let harness = Harness::start().await;
    harness.provider.refuses_consent.store(true, Ordering::SeqCst);
    let ticket = harness.ticket(&harness.client_id().await).await;

    let consented = harness.consent(&[("ticket", &ticket)], Some(&harness.gateway)).await;
    let callback = harness.browse(consented).await;

    assert_eq!(param(&callback, "error").as_deref(), Some("access_denied"));
    assert_eq!(param(&callback, "state").as_deref(), Some("host state&="));
    assert_eq!(param(&callback, "code"), None);
}

#[tokio::test]
async fn a_code_is_redeemed_once_and_only_with_its_proof() {
    let harness = Harness::start().await;
    let client_id = harness.client_id().await;
    let other = {
        let body: Value = harness
            .register("http://localhost:1/other")
            .await
            .json()
            .await
            .expect("json");
        body["client_id"].as_str().expect("client_id").to_owned()
    };

    for (client, verifier, redirect) in [
        (
            client_id.as_str(),
            "wrong-verifier-wrong-verifier-wrong-verifier-00",
            HOST_CALLBACK,
        ),
        (client_id.as_str(), "", HOST_CALLBACK),
        (client_id.as_str(), VERIFIER, "http://localhost:54546/callback"),
        (other.as_str(), VERIFIER, HOST_CALLBACK),
    ] {
        let code = harness.code(&client_id).await;
        let refused = harness.exchange(client, &code, verifier, redirect).await;
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST, "{verifier} {redirect}");
        // The failed attempt spent the code.
        let late = harness.exchange(&client_id, &code, VERIFIER, HOST_CALLBACK).await;
        assert_eq!(late.status(), StatusCode::BAD_REQUEST);
    }

    let code = harness.code(&client_id).await;
    let first = harness.exchange(&client_id, &code, VERIFIER, HOST_CALLBACK).await;
    let second = harness.exchange(&client_id, &code, VERIFIER, HOST_CALLBACK).await;
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(second.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn with_a_local_token_the_login_requires_it_and_the_issued_token_does_not_replace_it() {
    let harness = Harness::start_with(Some(LOCAL)).await;

    let anonymous = harness.call(None).await;
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    assert!(anonymous.headers().get(WWW_AUTHENTICATE).is_none());
    assert!(harness.call(Some(LOCAL)).await.headers().contains_key(WWW_AUTHENTICATE));

    let client_id = harness.client_id().await;
    for form_token in [None, Some("wrong")] {
        let ticket = harness.ticket(&client_id).await;
        let mut form = vec![("ticket", ticket.as_str())];
        form.extend(form_token.map(|value| ("gateway_token", value)));
        let response = harness.consent(&form, Some(&harness.gateway)).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{form_token:?}");
    }
    assert_eq!(harness.provider.registrations.load(Ordering::SeqCst), 0);

    let ticket = harness.ticket(&client_id).await;
    let consented = harness
        .consent(&[("ticket", &ticket), ("gateway_token", LOCAL)], Some(&harness.gateway))
        .await;
    let callback = harness.browse(consented).await;
    let code = param(&callback, "code").expect("code");
    let issued: Value = harness
        .exchange(&client_id, &code, VERIFIER, HOST_CALLBACK)
        .await
        .json()
        .await
        .expect("json");
    let issued = issued["access_token"].as_str().expect("token");

    assert_eq!(harness.call(Some(issued)).await.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(harness.call(Some(LOCAL)).await.status(), StatusCode::OK);
}

/// The same flow driven by the SDK's OAuth client, so discovery, registration,
/// PKCE and `iss` checks are ones a host really runs.
#[tokio::test]
async fn the_mcp_sdk_client_completes_the_flow() {
    let harness = Harness::start().await;
    let server = format!("{}/mcp/remote", harness.gateway);
    let mut manager = AuthorizationManager::new(server.as_str()).await.expect("manager");
    let metadata = manager.resolve_metadata().await.expect("metadata");
    assert!(metadata.source.is_discovered());
    manager.set_metadata(metadata.metadata);
    let session = AuthorizationSession::new(manager, AuthorizationRequest::new(HOST_CALLBACK))
        .await
        .map_err(|(_, error)| error)
        .expect("session");

    let authorize = Url::parse(session.get_authorization_url()).expect("url");
    let page = harness
        .http
        .get(authorize)
        .send()
        .await
        .expect("send")
        .text()
        .await
        .expect("page");
    let ticket = hidden(&page, "ticket");
    let consented = harness.consent(&[("ticket", ticket)], Some(&harness.gateway)).await;
    let callback = harness.browse(consented).await;

    session.handle_callback_url(callback.as_str()).await.expect("exchange");
}

#[tokio::test]
async fn a_registered_client_is_told_what_is_wrong_with_its_request() {
    let harness = Harness::start().await;
    let good = harness.authorize_url(&harness.client_id().await);

    for (name, value, error) in [
        ("response_type", Some("token"), "unsupported_response_type"),
        ("response_type", None, "invalid_request"),
        ("code_challenge", None, "invalid_request"),
        ("code_challenge", Some("short"), "invalid_request"),
        ("code_challenge_method", Some("plain"), "invalid_request"),
        ("code_challenge_method", None, "invalid_request"),
        ("resource", Some("https://other.example/mcp"), "invalid_target"),
    ] {
        let url = replaced(&good, name, value);
        let response = harness.http.get(url.clone()).send().await.expect("send");

        assert_eq!(response.status(), StatusCode::SEE_OTHER, "{url}");
        let back = location(&response);
        assert!(back.as_str().starts_with(&format!("{HOST_CALLBACK}?")), "{back}");
        assert_eq!(param(&back, "error").as_deref(), Some(error), "{url}");
        assert_eq!(param(&back, "state").as_deref(), Some("host state&="));
        assert_eq!(param(&back, "iss"), Some(format!("{}/mcp/remote", harness.gateway)));
        assert_eq!(param(&back, "code"), None);
    }
    assert_eq!(harness.provider.registrations.load(Ordering::SeqCst), 0);
}

/// The gateway must still be waiting while `step` is held upstream, and be done
/// once it has answered.
async fn drains_after(harness: &Harness, gate: &Gate, step: reqwest::RequestBuilder) {
    gate.hold();
    let (response, ()) = tokio::join!(step.send(), async {
        gate.entered.notified().await;
        harness.readiness.begin_shutdown();
        assert!(
            harness.readiness.drained().now_or_never().is_none(),
            "shutdown would not wait for this request"
        );
        gate.release.notify_one();
    });

    assert_eq!(response.expect("send").status(), StatusCode::SEE_OTHER);
    assert!(harness.readiness.drained().now_or_never().is_some());
}

#[tokio::test]
async fn shutdown_waits_for_a_consent_in_progress() {
    let harness = Harness::start().await;
    let ticket = harness.ticket(&harness.client_id().await).await;
    let consent = harness
        .http
        .post(format!("{}/mcp/remote/oauth/consent", harness.gateway))
        .header("origin", &harness.gateway)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(format!("ticket={ticket}"));

    drains_after(&harness, &harness.provider.register_gate, consent).await;
}

#[tokio::test]
async fn shutdown_waits_for_a_callback_in_progress() {
    let harness = Harness::start().await;
    let ticket = harness.ticket(&harness.client_id().await).await;
    let consented = harness.consent(&[("ticket", &ticket)], Some(&harness.gateway)).await;
    let at_provider = harness.http.get(location(&consented)).send().await.expect("send");

    drains_after(
        &harness,
        &harness.provider.token_gate,
        harness.http.get(location(&at_provider)),
    )
    .await;
}
