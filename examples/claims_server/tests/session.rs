//! Exercise the same persisted, certificate-bound session on both transports.

mod support;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::middleware::from_fn_with_state;
use axum::routing::get;
use axum::{Extension, Router};
use buffa_types::google::protobuf::StringValue;
use claims_server_example::proto::example::v1::IdentityService;
use connectrpc::{Encodable, RequestContext, Response, ServiceRequest, ServiceResult};
use hyper::server::conn::http1;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use reqwest::{Client, StatusCode};
use tempfile::tempdir;
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_rustls::rustls::ServerConnection;
use trogon_claims::axum::PresentedProof;
use trogon_claims::{
    AuthenticatedPrincipal, AuthenticationType, Classified, Direct, DynamicClaims, Identity, IngestProfile, MutualTls,
    NameClaimType, PrimaryIdentityIndex, Principal, PrincipalKind, RawClaims, Refined, RoleClaimType, RoleName,
    SenderConstrained, WellKnownClaim,
};
use trogon_claims_middleware::axum::require_bearer;
use trogon_claims_middleware::connectrpc::refined;
use trogon_claims_middleware::{BearerAuth, VerificationError};
use trogon_claims_session::{SessionToken, SessionVerifier, SqliteSessions};

use crate::support::Peers;

type Required = Refined<Classified, Direct, SenderConstrained<MutualTls>>;
type Caller = AuthenticatedPrincipal<DynamicClaims, Required>;

fn describe(caller: Caller) -> String {
    assert_eq!(
        caller.key().issuer().as_str(),
        "directory",
        "primary issuer survives restore"
    );
    assert_eq!(
        caller.kind().as_str(),
        "person",
        "current classification replaces the original"
    );
    assert!(
        caller.primary().is_in_role(&RoleName::try_new("member").expect("role")),
        "role survives restore"
    );
    assert_eq!(
        caller.authenticated_identities().count(),
        2,
        "both identities survive restore"
    );
    caller.key().sub().as_str().to_owned()
}

struct Service;

impl IdentityService for Service {
    async fn who_am_i<'a>(
        &'a self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, buffa_types::Empty>,
    ) -> ServiceResult<impl Encodable<StringValue> + Send + use<'a>> {
        let caller = refined::<DynamicClaims, Required>(&ctx)?;
        Response::ok(StringValue::from(describe(caller)))
    }

    async fn private_who_am_i<'a>(
        &'a self,
        ctx: RequestContext,
        request: ServiceRequest<'_, buffa_types::Empty>,
    ) -> ServiceResult<impl Encodable<StringValue> + Send + use<'a>> {
        self.who_am_i(ctx, request).await
    }
}

fn routes(store: &SqliteSessions, connection: &ServerConnection) -> Router {
    let verifier = store
        .for_connection(connection, |key| {
            if key.sub().as_str() != "reader" {
                return Err(VerificationError::Invalid);
            }
            Ok(PrincipalKind::try_new("person").expect("current classification"))
        })
        .expect("client certificate");
    let proof = PresentedProof::<MutualTls>::new(verifier.thumbprint());
    let auth = BearerAuth::new(verifier);
    let rpc = connectrpc::Router::new()
        .add_service(Arc::new(Service))
        .into_axum_service()
        .with_interceptor(auth.clone());
    Router::new()
        .route("/me", get(async |caller: Caller| describe(caller)))
        .route_layer(from_fn_with_state(auth, require_bearer::<SessionVerifier>))
        .fallback_service(rpc)
        .layer(Extension(proof))
}

fn principal(thumbprint: &str) -> Principal {
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").expect("scheme"),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let identity = |value: serde_json::Value| {
        let raw = RawClaims::from_slice(&serde_json::to_vec(&value).expect("claims")).expect("input");
        Identity::<DynamicClaims>::ingest(&raw, &profile)
            .expect("valid identity")
            .into_identity()
    };
    let first = identity(serde_json::json!({"iss":"other", "sub":"secondary"}));
    let primary = identity(serde_json::json!({
        "iss":"directory", "sub":"reader", "roles":["member"], "cnf":{"x5t#S256":thumbprint}
    }))
    .try_with_kind(PrincipalKind::try_new("old").expect("original classification"))
    .expect("primary");
    Principal::new(first)
        .with_identity(primary)
        .try_with_primary(PrimaryIdentityIndex::new(1))
        .expect("selected")
}

async fn exercise(store: &SqliteSessions, peers: &Peers, client: &Client, token: &SessionToken, expected: StatusCode) {
    for (path, rpc) in [("/me", false), ("/example.v1.IdentityService/WhoAmI", true)] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("listen");
        let url = format!("https://{}{path}", listener.local_addr().expect("address"));
        let serve = async {
            let (io, _) = listener.accept().await.expect("accept");
            let stream = peers.acceptor.accept(io).await.expect("authenticated peer");
            let router = routes(store, stream.get_ref().1);
            http1::Builder::new()
                .keep_alive(false)
                .serve_connection(TokioIo::new(stream), TowerToHyperService::new(router))
                .await
                .expect("serve");
        };
        let request = async {
            let request = if rpc {
                client
                    .post(url)
                    .header("Connect-Protocol-Version", "1")
                    .header("Content-Type", "application/json")
                    .body("{}")
            } else {
                client.get(url)
            };
            let response = request
                .bearer_auth(token.expose_for_authorization())
                .send()
                .await
                .expect("HTTPS request");
            assert_eq!(response.status(), expected, "{path}");
            if expected.is_success() {
                let subject = if rpc {
                    response.json::<String>().await.expect("Connect")
                } else {
                    response.text().await.expect("HTTP")
                };
                assert_eq!(subject, "reader", "preserve the selected primary on {path}");
            } else {
                assert_eq!(
                    response.headers().contains_key(http::header::WWW_AUTHENTICATE),
                    expected == StatusCode::UNAUTHORIZED,
                    "only credential failures challenge on {path}"
                );
                if rpc {
                    let body = response.json::<serde_json::Value>().await.expect("Connect failure");
                    assert_eq!(
                        body["code"],
                        if expected == StatusCode::UNAUTHORIZED {
                            "unauthenticated"
                        } else {
                            "unavailable"
                        },
                        "Connect code must agree with HTTP status"
                    );
                }
            }
        };
        timeout(Duration::from_secs(10), async { tokio::join!(serve, request) })
            .await
            .expect("bounded exchange");
    }
}

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

#[tokio::test]
async fn fresh_peer_proof_revocation_and_expiry_on_both_transports() {
    let peers = support::peers();
    let dir = tempdir().expect("temporary directory");
    let path = dir.path().join("sessions.db");
    let now = Arc::new(AtomicU64::new(100));
    let clock = || {
        let now = Arc::clone(&now);
        move || at(now.load(Ordering::SeqCst))
    };
    let store = SqliteSessions::open_with_clock(&path, clock()).await.expect("open");
    let caller = principal(&peers.thumbprint);
    let token = store.issue(&caller, at(200)).await.expect("issue");
    let other = store.issue(&caller, at(200)).await.expect("issue");
    drop(store);
    let store = SqliteSessions::open_with_clock(&path, clock()).await.expect("reopen");
    exercise(&store, &peers, &peers.owner, &token, StatusCode::OK).await;
    exercise(&store, &peers, &peers.other, &token, StatusCode::UNAUTHORIZED).await;
    assert!(store.revoke(&token).await.expect("revoke"), "existing session");
    exercise(&store, &peers, &peers.owner, &token, StatusCode::UNAUTHORIZED).await;
    exercise(&store, &peers, &peers.owner, &other, StatusCode::OK).await;
    now.store(200, Ordering::SeqCst);
    exercise(&store, &peers, &peers.owner, &other, StatusCode::UNAUTHORIZED).await;
}

#[tokio::test]
async fn clients_without_a_certificate_do_not_reach_http() {
    let peers = support::peers();
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("listen");
    let address = listener.local_addr().expect("address");
    let handshake = async {
        let (io, _) = listener.accept().await.expect("accept");
        peers.acceptor.accept(io).await
    };
    let request = peers.anonymous.get(format!("https://{address}/me")).send();
    let (server, client) = timeout(Duration::from_secs(10), async { tokio::join!(handshake, request) })
        .await
        .expect("bounded handshake");
    assert!(server.is_err() && client.is_err(), "mandatory mTLS");
}
