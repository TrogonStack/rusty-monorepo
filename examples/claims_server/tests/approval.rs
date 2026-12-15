//! Run with `mise run claims:approval` against disposable loopback services.

#[path = "../../../crates/trogon_claims_jwt/tests/support/mod.rs"]
pub mod jwks;
#[path = "support/spice.rs"]
mod spice;

use std::io::{self, Write};
use std::net::SocketAddr;
use std::time::Duration;

use claims_server_example::approval::{outbox, routes};
use claims_server_example::proto::example::v1::ApprovalServiceClient;
use connectrpc::client::{CallOptions, ClientConfig, HttpClient};
use connectrpc::ErrorCode;
use http::header::{AUTHORIZATION, CACHE_CONTROL, WWW_AUTHENTICATE};
use http::{HeaderMap, StatusCode};
use reqwest::Client;
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio::net::TcpListener;
use trogon_claims_spicedb::{SpiceDb, SpiceDbConfig};

type TestError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone, Copy, Debug)]
enum Operation {
    Direct,
    Delegated,
    Private,
}

struct Clients {
    address: SocketAddr,
    http: Client,
    rpc: ApprovalServiceClient<HttpClient>,
}

impl Clients {
    fn new(address: SocketAddr) -> Result<Self, TestError> {
        let timeout = Duration::from_secs(5);
        let config = ClientConfig::new(format!("http://{address}").parse()?)
            .proto()
            .with_default_timeout(timeout);
        Ok(Self {
            address,
            http: Client::builder().no_proxy().timeout(timeout).build()?,
            rpc: ApprovalServiceClient::new(HttpClient::plaintext(), config),
        })
    }

    async fn http(&self, op: Operation, id: &str, headers: &HeaderMap, expected: StatusCode) -> Result<(), TestError> {
        let path = match op {
            Operation::Direct => format!("/documents/{id}/approve"),
            Operation::Delegated => format!("/documents/{id}/approve-on-behalf-of"),
            Operation::Private => format!("/private/documents/{id}/approve"),
        };
        let res = self
            .http
            .post(format!("http://{}{path}", self.address))
            .headers(headers.clone())
            .send()
            .await?;
        assert_eq!(res.status(), expected, "HTTP {path}");
        if matches!(op, Operation::Private) && expected == StatusCode::NOT_FOUND {
            assert_eq!(
                res.headers()[CACHE_CONTROL],
                "no-store",
                "private failure is never cacheable"
            );
            assert!(!res.headers().contains_key(WWW_AUTHENTICATE), "hide the challenge");
            assert!(res.bytes().await?.is_empty(), "hide the reason");
        }
        Ok(())
    }

    async fn rpc(
        &self,
        op: Operation,
        id: &str,
        headers: &HeaderMap,
        expected: Option<ErrorCode>,
    ) -> Result<(), TestError> {
        let mut options = CallOptions::default();
        if let Some(value) = headers.get(AUTHORIZATION) {
            options = options.with_header(AUTHORIZATION, value.clone());
        }
        let result = match op {
            Operation::Direct => self.rpc.approve_with_options(id.into(), options).await,
            Operation::Delegated => self.rpc.approve_on_behalf_of_with_options(id.into(), options).await,
            Operation::Private => self.rpc.private_approve_with_options(id.into(), options).await,
        };
        let error = result.err();
        assert_eq!(error.as_ref().map(|e| e.code), expected, "RPC {op:?} {id}");
        if matches!(op, Operation::Private) && expected == Some(ErrorCode::NotFound) {
            let error = error.expect("private failure");
            assert_eq!(error.message.as_deref(), Some("not found"), "generic public reason");
            assert_eq!(error.response_headers()[CACHE_CONTROL], "no-store", "no caching");
            assert!(!error.response_headers().contains_key(WWW_AUTHENTICATE), "no challenge");
        }
        Ok(())
    }

    async fn denied(&self, op: Operation, id: &str, headers: &HeaderMap, error: ErrorCode) -> Result<(), TestError> {
        self.http(op, id, headers, error.http_status()).await?;
        self.rpc(op, id, headers, Some(error)).await
    }
}

fn credential(issuer: &jwks::Issuer, subject: &str, actor: Option<Value>) -> HeaderMap {
    let mut claims = jwks::claims();
    claims["sub"] = json!(subject);
    if let Some(actor) = actor {
        claims["act"] = actor;
    }
    issuer.sign(&claims)
}

fn workflow(issuer: &jwks::Issuer, prior: Value) -> HeaderMap {
    credential(
        issuer,
        "account-a",
        Some(json!({"iss":"https://services.example","sub":"app-3","act":prior,"scope":"write"})),
    )
}

async fn exercise(clients: &Clients, issuer: &jwks::Issuer, pool: &PgPool) -> Result<(), TestError> {
    check_rejections(clients, issuer).await?;
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
        .fetch_one(pool)
        .await?;
    assert_eq!(before, 0, "denied operations cannot enqueue events");
    let alice = credential(issuer, "account-a", None);
    let delegated = credential(
        issuer,
        "account-a",
        Some(json!({"iss":"https://services.example","sub":"app-1"})),
    );
    let client = credential(
        issuer,
        "account-a",
        Some(json!({"iss":"https://services.example","client_id":"assistant-client"})),
    );
    clients
        .http(Operation::Direct, "http", &alice, StatusCode::NO_CONTENT)
        .await?;
    clients.rpc(Operation::Direct, "rpc", &alice, None).await?;
    clients
        .http(Operation::Delegated, "via-http", &delegated, StatusCode::NO_CONTENT)
        .await?;
    clients.rpc(Operation::Delegated, "via-rpc", &client, None).await?;
    clients
        .denied(Operation::Direct, "http", &alice, ErrorCode::Aborted)
        .await?;
    let chain = workflow(
        issuer,
        json!({"iss":"https://services.example","sub":"app-1","roles":["member"]}),
    );
    clients
        .http(Operation::Delegated, "chain-http", &chain, StatusCode::NO_CONTENT)
        .await?;
    let deeper = workflow(
        issuer,
        json!({
            "iss":"https://services.example", "client_id":"assistant-client",
            "act":{"iss":"https://services.example","sub":"app-2","scope":"read"}
        }),
    );
    clients.rpc(Operation::Delegated, "chain-rpc", &deeper, None).await?;
    check_events(pool).await?;
    check_history_limit(clients, issuer, pool).await
}

async fn check_history_limit(clients: &Clients, issuer: &jwks::Issuer, pool: &PgPool) -> Result<(), TestError> {
    let mut prior = json!({"iss":"https://retired.example","sub":"app-1","scope":"archived"});
    for _ in 0..5 {
        prior = json!({"iss":"https://services.example","sub":"app-1","act":prior});
    }
    prior = json!({"iss":"https://retired.example","client_id":"app-1","act":prior});
    prior = json!({"sub":"app-1","act":prior});
    prior = json!({"iss":"https://retired.example","sub":"app-1","act":prior});

    let too_deep = workflow(issuer, json!({"sub":"extra","act":prior}));
    clients
        .denied(Operation::Delegated, "protected", &too_deep, ErrorCode::Unauthenticated)
        .await?;
    let limit = workflow(issuer, prior);
    clients.rpc(Operation::Delegated, "protected", &limit, None).await?;

    let delivered = outbox::deliver_one(pool, |event| async move {
        let actor = &event["data"]["actor"];
        assert_eq!(actor["sub"], "alice", "represented user");
        assert_eq!(actor["act"]["sub"], "workflow", "current actor");
        let mut node = &actor["act"];
        let mut history = Vec::new();
        while let Some(next) = node.get("act") {
            history.push(next["sub"].as_str().expect("every hop has an audit ID"));
            node = next;
        }
        assert_eq!(history.len(), 9, "keep every prior actor");
        assert_eq!(&history[3..8], &["assistant"; 5], "preserve repeated service IDs");
        assert_eq!(history[0], history[8], "the same key has the same audit ID");
        assert_ne!(history[0], history[1], "issuer distinguishes identities");
        assert_ne!(history[0], history[2], "subject and client IDs are distinct");
        assert!(
            history[..3].iter().all(|id| id.starts_with("unmapped:")),
            "isolate unresolved history from local subjects"
        );
        let serialized = actor.to_string();
        for private in ["app-1", "retired.example", "archived"] {
            assert!(
                !serialized.contains(private),
                "do not forward unmapped identity fields or claims"
            );
        }
        Ok(())
    })
    .await?;
    assert!(delivered, "publish the full chain at the depth limit");
    Ok(())
}

async fn check_events(pool: &PgPool) -> Result<(), TestError> {
    let rows: Vec<(String, Value)> = sqlx::query_as(
        "SELECT d.id, o.event->'data'->'actor' FROM documents d JOIN outbox o
         ON o.event->'data'->>'document_id' = d.id WHERE d.status = 'approved' ORDER BY d.id",
    )
    .fetch_all(pool)
    .await?;
    let direct = json!({"sub":"alice"});
    let delegated = json!({"sub":"alice","act":{"sub":"assistant"}});
    let chain = json!({"sub":"alice","act":{"sub":"workflow","act":{"sub":"assistant"}}});
    let deeper =
        json!({"sub":"alice","act":{"sub":"workflow","act":{"sub":"assistant","act":{"sub":"other-service"}}}});
    assert_eq!(
        rows,
        vec![
            ("chain-http".into(), chain),
            ("chain-rpc".into(), deeper),
            ("http".into(), direct.clone()),
            ("rpc".into(), direct),
            ("via-http".into(), delegated.clone()),
            ("via-rpc".into(), delegated)
        ],
        "preserve the resolved subject and actor chain in order without extra claims"
    );

    // The example sink acknowledges a synthetic CloudEvent once it reaches stdout.
    let mut delivered = 0;
    while outbox::deliver_one(pool, |event| async move { writeln!(io::stdout().lock(), "{event}") }).await? {
        delivered += 1;
    }
    assert_eq!(
        delivered,
        rows.len(),
        "deliver each committed event once in this successful run"
    );
    Ok(())
}

async fn check_rejections(clients: &Clients, issuer: &jwks::Issuer) -> Result<(), TestError> {
    let alice = credential(issuer, "account-a", None);
    let bob = credential(issuer, "account-b", None);
    let actor = json!({"iss":"https://services.example","sub":"app-1"});
    let delegated = credential(issuer, "account-a", Some(actor.clone()));
    clients
        .denied(Operation::Direct, "http", &HeaderMap::new(), ErrorCode::Unauthenticated)
        .await?;
    let service = credential(issuer, "app-1", None);
    clients
        .denied(Operation::Direct, "http", &service, ErrorCode::PermissionDenied)
        .await?;
    let mut eligible = jwks::claims();
    eligible["sub"] = json!("account-a");
    eligible["may_act"] = actor.clone();
    clients
        .denied(
            Operation::Delegated,
            "via-http",
            &issuer.sign(&eligible),
            ErrorCode::PermissionDenied,
        )
        .await?;
    clients
        .denied(Operation::Direct, "http", &bob, ErrorCode::PermissionDenied)
        .await?;
    clients
        .denied(Operation::Direct, "http", &delegated, ErrorCode::PermissionDenied)
        .await?;
    clients
        .denied(Operation::Delegated, "via-http", &alice, ErrorCode::PermissionDenied)
        .await?;
    clients
        .denied(Operation::Direct, "conditional", &alice, ErrorCode::PermissionDenied)
        .await?;
    clients
        .denied(Operation::Direct, "self", &alice, ErrorCode::PermissionDenied)
        .await?;
    clients
        .denied(Operation::Direct, "missing", &alice, ErrorCode::NotFound)
        .await?;
    clients
        .denied(Operation::Delegated, "self", &delegated, ErrorCode::PermissionDenied)
        .await?;
    clients
        .denied(Operation::Delegated, "other", &delegated, ErrorCode::PermissionDenied)
        .await?;
    let chain = workflow(issuer, actor.clone());
    for (op, id) in [
        (Operation::Direct, "chain-http"),
        (Operation::Delegated, "self"),
        (Operation::Delegated, "other"),
    ] {
        clients.denied(op, id, &chain, ErrorCode::PermissionDenied).await?;
    }
    for credential in [
        credential(issuer, "account-b", Some(actor.clone())),
        credential(
            issuer,
            "account-a",
            Some(json!({"iss":"https://services.example","sub":"app-2"})),
        ),
        credential(
            issuer,
            "account-a",
            Some(json!({"iss":"https://other.example","sub":"app-1"})),
        ),
        credential(issuer, "account-a", Some(json!({"sub":"app-1"}))),
        credential(
            issuer,
            "account-a",
            Some(json!({"iss":"https://services.example","sub":"app-2","act":actor})),
        ),
    ] {
        clients
            .denied(
                Operation::Delegated,
                "protected",
                &credential,
                ErrorCode::PermissionDenied,
            )
            .await?;
    }
    for (id, headers) in [("http", &bob), ("missing", &alice), ("http", &HeaderMap::new())] {
        clients
            .denied(Operation::Private, id, headers, ErrorCode::NotFound)
            .await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL and SpiceDB from mise run claims:approval"]
async fn verified_approvals_reach_the_transaction_with_the_same_actor_over_both_transports() -> Result<(), TestError> {
    let endpoint = std::env::var("CLAIMS_SPICEDB_ENDPOINT")?;
    let token = std::env::var("CLAIMS_SPICEDB_TOKEN")
        .ok()
        .ok_or("missing fixture token")?;
    spice::seed(&endpoint, &token).await?;
    let permissions = SpiceDb::connect(SpiceDbConfig {
        endpoint: &endpoint,
        service_credential: &token,
        deadline: Duration::from_secs(5),
    })
    .await?;
    let url = std::env::var("CLAIMS_POSTGRES_URL")
        .ok()
        .ok_or("missing fixture database")?;
    let pool = PgPool::connect(&url).await?;
    outbox::initialize(&pool).await?;
    sqlx::query(
        "INSERT INTO documents (id, author_id) VALUES
        ('http','writer'),('rpc','writer'),('via-http','writer'),('via-rpc','writer'),
        ('chain-http','writer'),('chain-rpc','writer'),
        ('self','alice'),('conditional','writer'),('protected','writer'),('other','writer')",
    )
    .execute(&pool)
    .await?;
    let issuer = jwks::Issuer::new("approval");
    let server = jwks::Server::new(&issuer.body()).await;
    let router = routes(server.auth(), permissions, pool.clone());
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let clients = Clients::new(listener.local_addr()?)?;
    let task = tokio::spawn(async move { axum::serve(listener, router).await });
    let result = async {
        exercise(&clients, &issuer, &pool).await?;
        pool.close().await;
        let alice = credential(&issuer, "account-a", None);
        clients
            .denied(Operation::Private, "protected", &alice, ErrorCode::Unavailable)
            .await
    }
    .await;
    task.abort();
    result?;
    assert_eq!(server.calls(), 1, "share the configured issuer key cache");
    Ok(())
}
