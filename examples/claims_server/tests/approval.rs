//! Run with `mise run claims:approval` against disposable loopback services.

#[path = "support/clients.rs"]
mod clients;
#[path = "../../../crates/trogon_claims_jwt/tests/support/mod.rs"]
pub mod jwks;
#[path = "support/spice.rs"]
mod spice;

use std::io::{self, Write};
use std::time::Duration;

use claims_server_example::approval::{outbox, routes};
use connectrpc::ErrorCode;
use http::{HeaderMap, StatusCode};
use serde_json::{json, Value};
use spicedb_grpc_tonic::v1::relationship_update::Operation as RelationshipOperation;
use spicedb_grpc_tonic::v1::{RelationshipUpdate, WriteRelationshipsRequest};
use sqlx::PgPool;
use tokio::net::TcpListener;
use tokio::time::timeout;
use tonic::service::Interceptor;
use trogon_claims_spicedb::{SpiceDb, SpiceDbConfig};

use clients::{credential, Clients, Operation};
use spice::{grant, object};

type TestError = Box<dyn std::error::Error + Send + Sync>;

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
        assert_eq!(
            history[0], "unmapped:e1d892a88358be8507a88c9d2a8caa5ef2f51673d69b4aa62d656704ba542dc7",
            "preserve the audit ID for the retired service"
        );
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

enum WaitPoint {
    DocumentLock,
    OutboxInsert,
}

async fn revoke_while_blocked(
    pool: &PgPool,
    writer: &mut spice::Writer<impl Interceptor>,
    wait_point: WaitPoint,
    document: &str,
    mut relationship: RelationshipUpdate,
    request: impl std::future::Future<Output = Result<(), TestError>>,
) -> Result<(), TestError> {
    let mut blocker = pool.begin().await?;
    match wait_point {
        WaitPoint::DocumentLock => {
            sqlx::query("SELECT id FROM documents WHERE id = $1 FOR UPDATE")
                .bind(document)
                .fetch_one(&mut *blocker)
                .await?;
        }
        WaitPoint::OutboxInsert => {
            sqlx::query("LOCK TABLE outbox IN SHARE MODE")
                .execute(&mut *blocker)
                .await?;
        }
    }
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *blocker)
        .await?;
    let revoke = async {
        // The outbox insert is strictly after the decisive SpiceDB revision.
        timeout(Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE NOT granted
                       AND $1 = ANY(pg_blocking_pids(pid))
                       AND (NOT $2 OR (relation = 'outbox'::regclass AND mode = 'RowExclusiveLock')))",
                )
                .bind(pid)
                .bind(matches!(wait_point, WaitPoint::OutboxInsert))
                .fetch_one(pool)
                .await?;
                if waiting {
                    return Ok::<_, sqlx::Error>(());
                }
                tokio::task::yield_now().await;
            }
        })
        .await??;
        relationship.operation = RelationshipOperation::Delete.into();
        writer
            .write_relationships(WriteRelationshipsRequest {
                updates: vec![relationship],
                ..Default::default()
            })
            .await?;
        blocker.rollback().await?;
        Ok::<_, TestError>(())
    };
    tokio::try_join!(request, revoke)?;
    match wait_point {
        WaitPoint::DocumentLock => assert_document(pool, document, "pending", 0).await,
        WaitPoint::OutboxInsert => assert_document(pool, document, "approved", 1).await,
    }
}

async fn assert_document(pool: &PgPool, document: &str, status: &str, events: i64) -> Result<(), TestError> {
    let row: (String, i64) = sqlx::query_as(
        "SELECT status, (SELECT count(*) FROM outbox WHERE event->'data'->>'document_id' = $1)
         FROM documents WHERE id = $1",
    )
    .bind(document)
    .fetch_one(pool)
    .await?;
    assert_eq!(row, (status.into(), events), "check document and outbox for {document}");
    Ok(())
}

async fn check_revocations(
    clients: &Clients,
    issuer: &jwks::Issuer,
    pool: &PgPool,
    writer: &mut spice::Writer<impl Interceptor>,
) -> Result<(), TestError> {
    let direct = credential(issuer, "account-a", None);
    let alice = object("user", "alice");
    revoke_while_blocked(
        pool,
        writer,
        WaitPoint::DocumentLock,
        "revoked-direct",
        grant(object("document", "revoked-direct"), "reviewer", alice.clone(), None),
        clients.http(Operation::Direct, "revoked-direct", &direct, StatusCode::FORBIDDEN),
    )
    .await?;
    let delegated = credential(
        issuer,
        "account-a",
        Some(json!({"iss":"https://services.example","sub":"app-1"})),
    );
    revoke_while_blocked(
        pool,
        writer,
        WaitPoint::DocumentLock,
        "revoked-delegated",
        grant(alice, "agent", object("service", "assistant"), None),
        clients.rpc(
            Operation::Delegated,
            "revoked-delegated",
            &delegated,
            Some(ErrorCode::PermissionDenied),
        ),
    )
    .await?;
    let late = "revoked-after-check";
    revoke_while_blocked(
        pool,
        writer,
        WaitPoint::OutboxInsert,
        late,
        grant(object("document", late), "reviewer", object("user", "alice"), None),
        clients.http(Operation::Direct, late, &direct, StatusCode::NO_CONTENT),
    )
    .await?;
    clients
        .denied(Operation::Direct, late, &direct, ErrorCode::PermissionDenied)
        .await?;
    assert_document(pool, late, "approved", 1).await
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL and SpiceDB from mise run claims:approval"]
async fn verified_approvals_reach_the_transaction_with_the_same_actor_over_both_transports() -> Result<(), TestError> {
    let endpoint = std::env::var("CLAIMS_SPICEDB_ENDPOINT")?;
    let token = std::env::var("CLAIMS_SPICEDB_TOKEN")
        .ok()
        .ok_or("missing fixture token")?;
    let mut writer = spice::seed(&endpoint, &token).await?;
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
        ('self','alice'),('conditional','writer'),('protected','writer'),('other','writer'),
        ('revoked-direct','writer'),('revoked-delegated','writer'),('revoked-after-check','writer')",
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
        check_revocations(&clients, &issuer, &pool, &mut writer).await?;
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
