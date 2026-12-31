use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{HeaderMap, HeaderValue, CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, post};
use axum::Router;
use rmcp::transport::auth::{
    AuthClient, AuthorizationManager, AuthorizationMetadata, OAuthClientConfig, StoredCredentials,
};
use rmcp::transport::CredentialStore as _;
use secrecy::SecretString;
use tokio::net::TcpListener;
use tokio::sync::Notify;

use super::*;
use crate::commands::mcp::serve::upstream::Upstream;
use crate::oauth::store::OAuthCredentialStore;
use crate::secrets::fake::FakeBackend;
use crate::secrets::{Backend, SecretPath};

const TOKEN: &str = "local-gateway-token";

#[derive(Clone, Debug)]
struct Seen {
    method: Method,
    path: String,
    headers: HeaderMap,
    body: String,
}

#[derive(Clone, Default)]
struct Mock {
    seen: Arc<Mutex<Vec<Seen>>>,
    release: Arc<Notify>,
}

impl Mock {
    fn requests(&self) -> Vec<Seen> {
        self.seen.lock().expect("lock").clone()
    }
}

async fn record(mock: &Mock, method: Method, path: &str, headers: &HeaderMap, body: String) {
    mock.seen.lock().expect("lock").push(Seen {
        method,
        path: path.to_owned(),
        headers: headers.clone(),
        body,
    });
}

async fn json_endpoint(State(mock): State<Mock>, method: Method, headers: HeaderMap, body: String) -> Response {
    record(&mock, method, "/json", &headers, body).await;
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE.as_str(), "application/json"),
            ("mcp-session-id", "session-from-upstream"),
            ("connection", "keep-alive"),
        ],
        r#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#,
    )
        .into_response()
}

async fn html_endpoint() -> Response {
    Response::builder()
        .header(CONTENT_TYPE, "text/html")
        .header("content-security-policy", "default-src * 'unsafe-inline'")
        .header("content-security-policy", "script-src *")
        .header("x-content-type-options", "sniff-away")
        .body(Body::from("<script>steal()</script>"))
        .expect("response")
}

async fn delete_endpoint(State(mock): State<Mock>, method: Method, headers: HeaderMap) -> Response {
    record(&mock, method, "/session", &headers, String::new()).await;
    StatusCode::ACCEPTED.into_response()
}

async fn sse_endpoint(State(mock): State<Mock>) -> Response {
    let release = Arc::clone(&mock.release);
    let stream = futures_util::stream::unfold(0u8, move |step| {
        let release = Arc::clone(&release);
        async move {
            match step {
                0 => Some((Ok::<_, std::io::Error>("data: first\n\n".as_bytes().to_vec()), 1)),
                1 => {
                    release.notified().await;
                    Some((Ok("data: second\n\n".as_bytes().to_vec()), 2))
                }
                _ => None,
            }
        }
    });
    Response::builder()
        .header(CONTENT_TYPE, "text/event-stream")
        .body(Body::from_stream(stream))
        .expect("response")
}

async fn expired_endpoint(State(mock): State<Mock>, method: Method, headers: HeaderMap, body: String) -> Response {
    record(&mock, method, "/guarded", &headers, body).await;
    let bearer = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    if bearer == "Bearer fresh-token" {
        return (
            StatusCode::OK,
            [(CONTENT_TYPE.as_str(), "application/json")],
            r#"{"result":"in"}"#,
        )
            .into_response();
    }
    (
        StatusCode::UNAUTHORIZED,
        [(
            WWW_AUTHENTICATE.as_str(),
            "Bearer resource_metadata=\"https://upstream.example/meta\"",
        )],
        "upstream says no",
    )
        .into_response()
}

async fn always_unauthorized(State(mock): State<Mock>, method: Method, headers: HeaderMap) -> Response {
    record(&mock, method, "/closed", &headers, String::new()).await;
    (
        StatusCode::UNAUTHORIZED,
        [(WWW_AUTHENTICATE.as_str(), "Bearer realm=\"upstream\"")],
        "no",
    )
        .into_response()
}

async fn insufficient_scope(State(mock): State<Mock>, method: Method, headers: HeaderMap) -> Response {
    record(&mock, method, "/scoped", &headers, String::new()).await;
    (
        StatusCode::FORBIDDEN,
        [
            (WWW_AUTHENTICATE.as_str(), "Bearer error=\"insufficient_scope\""),
            ("proxy-authenticate", "Basic realm=\"p\""),
        ],
        "no",
    )
        .into_response()
}

async fn token_endpoint(State(mock): State<Mock>, method: Method, headers: HeaderMap, body: String) -> Response {
    record(&mock, method, "/token", &headers, body).await;
    (
        StatusCode::OK,
        [(CONTENT_TYPE.as_str(), "application/json")],
        r#"{"access_token":"fresh-token","token_type":"bearer","expires_in":3600,"refresh_token":"refresh-2"}"#,
    )
        .into_response()
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_task_handle,
        reason = "the server lives as long as the test process and is never joined"
    )
)]
async fn serve_on_loopback(app: Router) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    addr
}

async fn mock_upstream() -> (Mock, std::net::SocketAddr) {
    let mock = Mock::default();
    let app = Router::new()
        .route("/json", any(json_endpoint))
        .route("/html", any(html_endpoint))
        .route("/session", any(delete_endpoint))
        .route("/sse", any(sse_endpoint))
        .route("/guarded", any(expired_endpoint))
        .route("/closed", any(always_unauthorized))
        .route("/scoped", any(insufficient_scope))
        .route("/token", post(token_endpoint))
        .with_state(mock.clone());
    let addr = serve_on_loopback(app).await;
    (mock, addr)
}

async fn oauth_client(upstream: std::net::SocketAddr, access_token: &str) -> AuthClient<reqwest::Client> {
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/guarded").expect("path");
    let store = OAuthCredentialStore::new(backend, path, "guarded", None);
    let raw = format!(
        r#"{{"client_id":"client","token_response":{{"access_token":"{access_token}","token_type":"bearer","refresh_token":"refresh-1"}},"granted_scopes":[]}}"#
    );
    let stored: StoredCredentials = serde_json::from_str(&raw).expect("credentials");
    store.save(stored).await.expect("save");
    let mut manager = AuthorizationManager::new(format!("http://{upstream}/guarded"))
        .await
        .expect("manager");
    manager.set_credential_store(store);
    let metadata: AuthorizationMetadata = serde_json::from_str(&format!(
        r#"{{"authorization_endpoint":"http://{upstream}/authorize","token_endpoint":"http://{upstream}/token"}}"#
    ))
    .expect("metadata");
    manager.set_metadata(metadata);
    manager
        .configure_client(OAuthClientConfig::new("client", format!("http://{upstream}/callback")))
        .expect("client");
    AuthClient::new(reqwest::Client::new(), manager)
}

struct Harness {
    mock: Mock,
    gateway: std::net::SocketAddr,
    http: reqwest::Client,
}

impl Harness {
    async fn start() -> Self {
        Self::start_with(Some(LocalToken::new(&SecretString::from(TOKEN)))).await
    }

    async fn start_with(token: Option<LocalToken>) -> Self {
        let (mock, upstream) = mock_upstream().await;
        let url = |path: &str| reqwest::Url::parse(&format!("http://{upstream}{path}")).expect("url");

        let mut configured = HeaderMap::new();
        configured.insert("x-configured", HeaderValue::from_static("from-config"));

        let servers = vec![
            (
                "page".to_owned(),
                Upstream::assembled("page", url("/html"), HeaderMap::new(), None),
            ),
            (
                "plain".to_owned(),
                Upstream::assembled("plain", url("/json"), configured, None),
            ),
            (
                "stream".to_owned(),
                Upstream::assembled("stream", url("/sse"), HeaderMap::new(), None),
            ),
            (
                "sessions".to_owned(),
                Upstream::assembled("sessions", url("/session"), HeaderMap::new(), None),
            ),
            (
                "scoped".to_owned(),
                Upstream::assembled("scoped", url("/scoped"), HeaderMap::new(), None),
            ),
            (
                "closed".to_owned(),
                Upstream::assembled("closed", url("/closed"), HeaderMap::new(), None),
            ),
            (
                "guarded".to_owned(),
                Upstream::assembled(
                    "guarded",
                    url("/guarded"),
                    HeaderMap::new(),
                    Some(oauth_client(upstream, "stale-token").await),
                ),
            ),
        ];
        let gateway = Arc::new(Gateway::new(
            token,
            Upstreams::resolved(servers, &["pending"]),
            Readiness::new(),
        ));
        let gateway = serve_on_loopback(router(gateway)).await;
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("client");
        Self { mock, gateway, http }
    }

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, format!("http://{}{path}", self.gateway))
            .bearer_auth(TOKEN)
    }
}

#[tokio::test]
async fn a_json_reply_and_its_session_id_reach_the_host_unchanged() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::POST, "/mcp/plain")
        .header("mcp-protocol-version", "2025-06-18")
        .header("mcp-session-id", "host-session")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#)
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["mcp-session-id"], "session-from-upstream");
    assert!(response.headers().get("connection").is_none() || response.headers()["connection"] != "keep-alive");
    assert_eq!(
        response.text().await.expect("body"),
        r#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#
    );

    let seen = harness.mock.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].headers["mcp-session-id"], "host-session");
    assert_eq!(seen[0].headers["mcp-protocol-version"], "2025-06-18");
    assert_eq!(seen[0].headers["x-configured"], "from-config");
    assert_eq!(seen[0].body, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
}

#[tokio::test]
async fn the_local_token_never_travels_upstream() {
    let harness = Harness::start().await;

    harness
        .request(Method::POST, "/mcp/plain")
        .header("origin", "http://localhost:3000")
        .body("{}")
        .send()
        .await
        .expect("send");

    let seen = harness.mock.requests();
    assert!(seen[0].headers.get("authorization").is_none(), "{:?}", seen[0].headers);
    assert!(seen[0].headers.get("origin").is_none(), "{:?}", seen[0].headers);
}

#[tokio::test]
async fn a_stream_is_passed_along_event_by_event() {
    let harness = Harness::start().await;

    let mut response = harness
        .request(Method::GET, "/mcp/stream")
        .header("accept", "text/event-stream")
        .send()
        .await
        .expect("send");
    assert_eq!(response.headers()[CONTENT_TYPE], "text/event-stream");

    // The upstream holds its second event until released: seeing the first
    // one now means nothing waited for the stream to end.
    let first = tokio::time::timeout(Duration::from_secs(5), response.chunk())
        .await
        .expect("first event must arrive before the stream ends")
        .expect("chunk")
        .expect("some");
    assert_eq!(&first[..], b"data: first\n\n");

    harness.mock.release.notify_one();
    let second = tokio::time::timeout(Duration::from_secs(5), response.chunk())
        .await
        .expect("second event")
        .expect("chunk")
        .expect("some");
    assert_eq!(&second[..], b"data: second\n\n");
}

#[tokio::test]
async fn closing_a_session_is_passed_along() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::DELETE, "/mcp/sessions")
        .header("mcp-session-id", "host-session")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let seen = harness.mock.requests();
    assert_eq!(seen[0].method, Method::DELETE);
    assert_eq!(seen[0].headers["mcp-session-id"], "host-session");
}

#[tokio::test]
async fn a_rejected_token_is_refreshed_once_and_the_request_retried() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::POST, "/mcp/guarded")
        .body(r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#)
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.expect("body"), r#"{"result":"in"}"#);

    let seen = harness.mock.requests();
    let sent: Vec<_> = seen
        .iter()
        .filter(|s| s.path == "/guarded")
        .map(|s| s.headers["authorization"].to_str().expect("ascii").to_owned())
        .collect();
    assert_eq!(sent, ["Bearer stale-token", "Bearer fresh-token"]);
    assert_eq!(seen.iter().filter(|s| s.path == "/token").count(), 1);
}

#[tokio::test]
async fn concurrent_rejections_share_one_refresh() {
    let harness = Harness::start().await;

    let send = || harness.request(Method::POST, "/mcp/guarded").body("{}").send();
    let (a, b, c) = tokio::join!(send(), send(), send());

    for response in [a, b, c] {
        assert_eq!(response.expect("send").status(), StatusCode::OK);
    }
    let refreshes = harness.mock.requests().iter().filter(|s| s.path == "/token").count();
    assert_eq!(refreshes, 1);
}

#[tokio::test]
async fn an_upstream_401_never_reaches_the_host() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::POST, "/mcp/closed")
        .body(r#"{"jsonrpc":"2.0","id":"abc","method":"ping"}"#)
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert!(response.headers().get(WWW_AUTHENTICATE).is_none());
    let body: serde_json::Value = response.json().await.expect("json");
    assert_eq!(body["id"], "abc");
    assert_eq!(body["error"]["code"], -32603);
    assert!(!body.to_string().contains("upstream says no"));
}

#[tokio::test]
async fn an_oauth_server_that_keeps_refusing_names_the_login_command() {
    let harness = Harness::start().await;
    // A second guarded request after the token is refreshed still reaches a
    // server that now refuses everything: build one that refuses the fresh token.
    let (_, upstream) = mock_upstream().await;
    let refused = Upstream::assembled(
        "guarded",
        reqwest::Url::parse(&format!("http://{upstream}/closed")).expect("url"),
        HeaderMap::new(),
        Some(oauth_client(upstream, "stale-token").await),
    );
    let gateway = Arc::new(Gateway::new(
        Some(LocalToken::new(&SecretString::from(TOKEN))),
        Upstreams::resolved([("guarded".to_owned(), refused)], &[]),
        Readiness::new(),
    ));
    let addr = serve_on_loopback(router(gateway)).await;
    drop(harness);

    let response = reqwest::Client::new()
        .post(format!("http://{addr}/mcp/guarded"))
        .bearer_auth(TOKEN)
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers()[WWW_AUTHENTICATE]
        .to_str()
        .expect("ascii")
        .contains("/.well-known/oauth-protected-resource/mcp/guarded"));
    let text = response.text().await.expect("body");
    assert!(text.contains("trg mcp auth login --server guarded"), "{text}");
}

#[tokio::test]
async fn a_missing_or_wrong_local_token_is_refused_before_anything_is_forwarded() {
    let harness = Harness::start().await;
    let url = format!("http://{}/mcp/plain", harness.gateway);

    let missing = harness.http.post(&url).body("{}").send().await.expect("send");
    let wrong = harness
        .http
        .post(&url)
        .bearer_auth("nope")
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    assert!(harness.mock.requests().is_empty());
}

#[tokio::test]
async fn without_a_configured_token_a_host_reaches_the_server_with_no_credentials() {
    let harness = Harness::start_with(None).await;

    let response = harness
        .http
        .post(format!("http://{}/mcp/plain", harness.gateway))
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(harness.mock.requests().len(), 1);
}

#[tokio::test]
async fn without_a_configured_token_a_request_from_a_web_page_is_still_refused() {
    let harness = Harness::start_with(None).await;

    let response = harness
        .http
        .post(format!("http://{}/mcp/plain", harness.gateway))
        .header("origin", "https://evil.example")
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(harness.mock.requests().is_empty());
}

#[tokio::test]
async fn a_request_from_a_web_page_is_refused() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::POST, "/mcp/plain")
        .header("origin", "https://evil.example")
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(harness.mock.requests().is_empty());
}

#[tokio::test]
async fn a_host_header_that_is_not_loopback_is_refused() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::POST, "/mcp/plain")
        .header("host", "rebind.example")
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn an_unknown_server_is_not_found() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::POST, "/mcp/nope")
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

async fn probe(harness: &Harness, path: &str) -> reqwest::Response {
    // No token, and a Host that the guard would refuse on a relayed route.
    harness
        .http
        .get(format!("http://{}{path}", harness.gateway))
        .header("host", "gateway.example")
        .header("origin", "https://example.com")
        .send()
        .await
        .expect("send")
}

#[tokio::test]
async fn readiness_and_liveness_answer_status_only_without_token_host_or_origin_checks() {
    let harness = Harness::start().await;

    for (path, body) in [("/-/readiness", "ok"), ("/-/liveness", "ok")] {
        let response = probe(&harness, path).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.text().await.expect("body"), body, "{path}");
    }
    assert!(harness.mock.requests().is_empty(), "a probe must not reach an upstream");
}

#[tokio::test]
async fn verbose_probes_list_each_check_as_pass_or_fail() {
    let readiness = Readiness::new();
    let gateway = Arc::new(Gateway::new(
        Some(LocalToken::new(&SecretString::from(TOKEN))),
        Upstreams::resolved([], &["pending"]),
        readiness.clone(),
    ));
    let addr = serve_on_loopback(router(gateway)).await;
    let http = reqwest::Client::new();
    let get = |path: &'static str| {
        let http = http.clone();
        async move {
            let response = http.get(format!("http://{addr}{path}")).send().await.expect("send");
            (response.status(), response.text().await.expect("body"))
        }
    };

    assert_eq!(
        get("/-/readiness?verbose").await,
        (StatusCode::OK, "serving pass\n".to_owned())
    );
    assert_eq!(
        get("/-/liveness?verbose").await,
        (StatusCode::OK, "process pass\n".to_owned())
    );

    readiness.begin_shutdown();

    assert_eq!(
        get("/-/readiness?verbose").await,
        (StatusCode::SERVICE_UNAVAILABLE, "serving fail\n".to_owned())
    );
    assert_eq!(
        get("/-/readiness").await,
        (StatusCode::SERVICE_UNAVAILABLE, "not ready".to_owned())
    );
}

#[tokio::test]
async fn unknown_operational_paths_are_not_found() {
    let harness = Harness::start().await;

    for path in ["/-/startup", "/-/metrics", "/-/healthz", "/healthz"] {
        assert_eq!(probe(&harness, path).await.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn readiness_fails_when_shutdown_begins_while_liveness_keeps_passing() {
    let readiness = Readiness::new();
    let gateway = Arc::new(Gateway::new(
        Some(LocalToken::new(&SecretString::from(TOKEN))),
        Upstreams::resolved([], &["pending"]),
        readiness.clone(),
    ));
    let addr = serve_on_loopback(router(gateway)).await;
    let http = reqwest::Client::new();
    let status = |path: &'static str| {
        let http = http.clone();
        async move {
            http.get(format!("http://{addr}{path}"))
                .send()
                .await
                .expect("send")
                .status()
        }
    };
    assert_eq!(status("/-/readiness").await, StatusCode::OK);

    readiness.begin_shutdown();

    assert_eq!(status("/-/readiness").await, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(status("/-/liveness").await, StatusCode::OK);
}

#[tokio::test]
async fn the_one_port_also_speaks_http2_without_tls() {
    let harness = Harness::start().await;
    let h2 = reqwest::Client::builder()
        .http2_prior_knowledge()
        .build()
        .expect("client");

    let response = h2
        .get(format!("http://{}/-/readiness", harness.gateway))
        .send()
        .await
        .expect("send");
    assert_eq!(response.version(), reqwest::Version::HTTP_2);
    assert_eq!(response.status(), StatusCode::OK);

    let relayed = h2
        .post(format!("http://{}/mcp/plain", harness.gateway))
        .bearer_auth(TOKEN)
        .body("{}")
        .send()
        .await
        .expect("send");
    assert_eq!(relayed.version(), reqwest::Version::HTTP_2);
    assert_eq!(relayed.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_server_whose_credentials_failed_is_resolved_again_on_the_next_request() {
    let (_, upstream) = mock_upstream().await;
    let refused = Upstream::assembled(
        "closedoauth",
        reqwest::Url::parse(&format!("http://{upstream}/closed")).expect("url"),
        HeaderMap::new(),
        Some(oauth_client(upstream, "stale-token").await),
    );
    let gateway = Arc::new(Gateway::new(
        Some(LocalToken::new(&SecretString::from(TOKEN))),
        Upstreams::resolved([("closedoauth".to_owned(), refused)], &[]),
        Readiness::new(),
    ));
    let addr = serve_on_loopback(router(Arc::clone(&gateway))).await;
    assert_eq!(gateway.upstreams.state(), [("closedoauth", true)]);

    let response = reqwest::Client::new()
        .post(format!("http://{addr}/mcp/closedoauth"))
        .bearer_auth(TOKEN)
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(gateway.upstreams.state(), [("closedoauth", false)]);
}

#[tokio::test]
async fn a_challenge_on_any_status_is_kept_from_the_host() {
    let harness = Harness::start().await;

    let response = harness
        .request(Method::POST, "/mcp/scoped")
        .body("{}")
        .send()
        .await
        .expect("send");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(response.headers().get(WWW_AUTHENTICATE).is_none());
    assert!(response.headers().get("proxy-authenticate").is_none());
}

/// What an upstream serves is served from the gateway's origin, where its
/// script could read the sign-in page's ticket and post consent by itself.
#[tokio::test]
async fn upstream_content_cannot_run_on_the_gateways_origin() {
    let harness = Harness::start().await;

    for path in ["/mcp/page", "/mcp/plain", "/mcp/scoped"] {
        let response = harness.request(Method::GET, path).send().await.expect("send");
        let all = |name: &str| {
            response
                .headers()
                .get_all(name)
                .iter()
                .map(|value| value.to_str().expect("ascii").to_owned())
                .collect::<Vec<_>>()
        };

        assert_eq!(all("content-security-policy"), ["sandbox"], "{path}");
        assert_eq!(all("x-content-type-options"), ["nosniff"], "{path}");
    }
}
