//! Exercise the outbox with a fresh private schema per test.

use std::future::pending;
use std::io;
use std::str::FromStr;
use std::time::Duration;

use claims_server_example::approval::outbox::{approve, deliver_one, initialize, Actor, ApprovalError, RelayError};
use serde_json::{json, Value};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use tokio::time::timeout;
use trogon_claims::ObjectId;

struct Fixture {
    pool: PgPool,
    schema: String,
    document: ObjectId,
}

impl Fixture {
    async fn new() -> Self {
        let url = std::env::var("CLAIMS_POSTGRES_URL").expect("use the disposable approval test runner");
        let schema = format!("approval_{:016x}", getrandom::u64().expect("unique schema"));
        let options = PgConnectOptions::from_str(&url)
            .expect("PostgreSQL settings")
            .options([("search_path", schema.as_str())]);
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await
            .expect("scratch database");
        sqlx::query(AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
            .execute(&pool)
            .await
            .expect("create isolated fixture schema");
        initialize(&pool).await.expect("create tables");
        sqlx::query("INSERT INTO documents (id, author_id) VALUES ('budget', 'alice')")
            .execute(&pool)
            .await
            .expect("pending document");
        Self {
            pool,
            schema,
            document: id("budget"),
        }
    }

    async fn verify(&self, status: &str, actor: Option<Value>) {
        let actual: String = sqlx::query_scalar("SELECT status FROM documents WHERE id = 'budget'")
            .fetch_one(&self.pool)
            .await
            .expect("stored status");
        assert_eq!(actual, status, "document state must agree with the outbox");
        let events: Vec<(String, Value)> = sqlx::query_as("SELECT id::text, event FROM outbox")
            .fetch_all(&self.pool)
            .await
            .expect("outbox rows");
        assert_eq!(
            events.len(),
            usize::from(actor.is_some()),
            "only a successful transition emits an event"
        );
        if let Some(actor) = actor {
            let (event_id, event) = &events[0];
            assert_eq!(
                event,
                &json!({
                    "specversion": "1.0",
                    "type": "example.document.approved.v2",
                    "source": "urn:example:documents",
                    "id": event_id,
                    "subject": "document:budget",
                    "datacontenttype": "application/json",
                    "data": {"document_id": "budget", "actor": actor}
                }),
                "persist only the approved CloudEvent fields and resolved identities"
            );
        }
    }

    async fn close(self) {
        sqlx::query(AssertSqlSafe(format!("DROP SCHEMA {} CASCADE", self.schema)))
            .execute(&self.pool)
            .await
            .expect("remove only this fixture schema");
        self.pool.close().await;
    }
}

fn id(value: &str) -> ObjectId {
    ObjectId::try_new(value.to_owned()).expect("fixture ID")
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL approval runner"]
async fn concurrent_approvals_emit_one_attributed_event() {
    let fixture = Fixture::new().await;
    let actor = Actor::User { id: id("bob") };
    let approve_once = || approve(&fixture.pool, &fixture.document, &actor);
    let result = tokio::join!(approve_once(), approve_once());
    assert!(
        matches!(
            result,
            (Ok(()), Err(ApprovalError::Conflict)) | (Err(ApprovalError::Conflict), Ok(()))
        ),
        "only one writer may approve the pending document"
    );
    fixture.verify("approved", Some(json!({"sub": "bob"}))).await;
    fixture.close().await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL approval runner"]
async fn lock_timeout_leaves_no_writes_and_allows_a_fresh_attempt() {
    let fixture = Fixture::new().await;
    let actor = Actor::User { id: id("bob") };
    let mut blocker = fixture.pool.begin().await.expect("hold pool connection");
    sqlx::query("SELECT id FROM documents WHERE id = 'budget' FOR UPDATE")
        .fetch_one(&mut *blocker)
        .await
        .expect("lock document");
    let result = timeout(
        Duration::from_secs(10),
        approve(&fixture.pool, &fixture.document, &actor),
    )
    .await
    .expect("the database must bound lock acquisition");
    assert!(
        matches!(result, Err(ApprovalError::Storage(sqlx::Error::Database(error))) if error.code().as_deref() == Some("55P03")),
        "lock contention must report lock_not_available"
    );
    blocker.rollback().await.expect("release document");
    fixture.verify("pending", None).await;
    approve(&fixture.pool, &fixture.document, &actor)
        .await
        .expect("a later attempt may acquire the lock");
    fixture.verify("approved", Some(json!({"sub":"bob"}))).await;
    fixture.close().await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL approval runner"]
async fn delegation_preserves_both_identities_and_author_restrictions() {
    let fixture = Fixture::new().await;
    let delegated = |user| Actor::OnBehalfOf {
        service: id("reviewer"),
        history: Default::default(),
        user: id(user),
    };
    for actor in [Actor::User { id: id("alice") }, delegated("alice")] {
        assert!(
            matches!(
                approve(&fixture.pool, &fixture.document, &actor).await,
                Err(ApprovalError::Forbidden)
            ),
            "acting through a service cannot grant self-approval"
        );
    }
    assert!(
        matches!(
            approve(&fixture.pool, &id("absent"), &delegated("bob")).await,
            Err(ApprovalError::NotFound)
        ),
        "absent document"
    );
    fixture.verify("pending", None).await;
    approve(&fixture.pool, &fixture.document, &delegated("bob"))
        .await
        .expect("delegated approval");
    fixture
        .verify(
            "approved",
            Some(json!({
                "sub": "bob", "act": {"sub": "reviewer"}
            })),
        )
        .await;
    fixture.close().await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL approval runner"]
async fn rejected_outbox_insert_rolls_back_the_status_change() {
    let fixture = Fixture::new().await;
    sqlx::query("ALTER TABLE outbox ADD CONSTRAINT reject_events CHECK (false)")
        .execute(&fixture.pool)
        .await
        .expect("force insertion failure");
    let result = approve(&fixture.pool, &fixture.document, &Actor::User { id: id("bob") }).await;
    assert!(
        matches!(result, Err(ApprovalError::Storage(sqlx::Error::Database(error))) if error.constraint() == Some("reject_events")),
        "the outbox failure must reach the caller"
    );
    fixture.verify("pending", None).await;
    fixture.close().await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL approval runner"]
async fn relay_skips_locked_events_and_retries_the_same_id_after_a_lost_ack() {
    let fixture = Fixture::new().await;
    let pool = &fixture.pool;
    approve(pool, &fixture.document, &Actor::User { id: id("bob") })
        .await
        .expect("approval");
    let stored: Value = sqlx::query_scalar("SELECT event FROM outbox")
        .fetch_one(pool)
        .await
        .expect("event");
    let first = deliver_one(pool, |event| {
        assert_eq!(event, stored, "publish the stored envelope");
        async {
            let competing = deliver_one(pool, |_| async { Ok(()) }).await.expect("competing worker");
            assert!(!competing, "a second relay must skip the in-flight event");
            Err(io::Error::other("lost acknowledgement"))
        }
    })
    .await;
    assert!(
        matches!(first, Err(RelayError::Publish(_))),
        "surface the unsuccessful publication"
    );
    let retried = deliver_one(pool, |event| async move {
        assert_eq!(event, stored, "retry with identical CloudEvent ID and body");
        Ok(())
    })
    .await
    .expect("retry");
    assert!(retried, "retry after an unsuccessful publication");
    let remaining = deliver_one(pool, |_| async { Ok(()) }).await.expect("drain");
    assert!(!remaining, "acknowledged event must not be delivered again");
    let delivered: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox WHERE delivered_at IS NOT NULL")
        .fetch_one(pool)
        .await
        .expect("delivery marker");
    assert_eq!(delivered, 1, "retain the acknowledged record");
    fixture.close().await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL approval runner"]
async fn stalled_publication_releases_the_claim_on_timeout() {
    let fixture = Fixture::new().await;
    let pool = &fixture.pool;
    approve(pool, &fixture.document, &Actor::User { id: id("bob") })
        .await
        .expect("approval");
    let stalled = timeout(Duration::from_secs(15), deliver_one(pool, |_| pending()))
        .await
        .expect("the relay must enforce its own deadline");
    assert!(
        matches!(stalled, Err(RelayError::Timeout(_))),
        "surface publication timeout"
    );
    let retried = deliver_one(pool, |_| async { Ok(()) }).await.expect("retry");
    assert!(retried, "the timed-out claim must be released");
    fixture.close().await;
}
