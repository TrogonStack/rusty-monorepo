//! Prove delivery and SQL deduplication with a disposable JetStream server.

use std::io::{self, Write};
use std::time::Duration;

use claims_server_example::approval::jetstream::{self, ApprovalStream, Receipt};
use claims_server_example::approval::outbox::{self, Actor, RelayError};
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio::process::Command;
use tokio::time::timeout;
use trogon_claims::object_id;

type TestResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

async fn receive(worker: &ApprovalStream, pool: &PgPool) -> TestResult<Receipt> {
    timeout(Duration::from_secs(10), async {
        loop {
            if let Some(receipt) = worker.consume_one(pool).await? {
                return Ok(receipt);
            }
        }
    })
    .await?
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL and JetStream from mise run claims:approval"]
async fn restart_after_publish_and_redelivery_after_rollback_count_one_approval() -> TestResult<()> {
    let database = std::env::var("CLAIMS_POSTGRES_URL")?;
    let broker = std::env::var("CLAIMS_NATS_URL")?;
    let pool = PgPool::connect(&database).await?;
    outbox::initialize(&pool).await?;
    jetstream::initialize(&pool).await?;
    sqlx::query("INSERT INTO documents (id, author_id) VALUES ('budget', 'bob')")
        .execute(&pool)
        .await?;
    let actor = Actor::OnBehalfOf {
        user: object_id!("alice"),
        service: object_id!("workflow"),
        history: Default::default(),
    };
    outbox::approve(&pool, &object_id!("budget"), &actor).await?;
    // Include an earlier service in the producer's audit history.
    sqlx::query(r#"UPDATE outbox SET event = jsonb_set(event, '{data,actor,act,act}', '{"sub":"assistant"}')"#)
        .execute(&pool)
        .await?;
    let original: Value = sqlx::query_scalar("SELECT event FROM outbox").fetch_one(&pool).await?;
    let worker = ApprovalStream::connect(&broker).await?;
    sqlx::query("ALTER TABLE outbox ADD CONSTRAINT interrupt_delivery CHECK (delivered_at IS NULL)")
        .execute(&pool)
        .await?;
    let interrupted = worker.publish_one(&pool).await;
    assert!(
        matches!(interrupted, Err(RelayError::Storage(sqlx::Error::Database(error))) if error.constraint() == Some("interrupt_delivery")),
        "fail the delivery marker after the broker acknowledges publication"
    );
    drop(worker);
    pool.close().await;

    let pool = PgPool::connect(&database).await?;
    jetstream::initialize(&pool).await?;
    let worker = ApprovalStream::connect(&broker).await?;
    sqlx::query("ALTER TABLE outbox DROP CONSTRAINT interrupt_delivery")
        .execute(&pool)
        .await?;
    assert!(worker.publish_one(&pool).await?, "retry the unmarked event");
    assert!(!worker.publish_one(&pool).await?, "outbox drained");

    sqlx::query("ALTER TABLE approval_totals ADD CONSTRAINT interrupt_effect CHECK (false)")
        .execute(&pool)
        .await?;
    let error = receive(&worker, &pool).await.err().expect("business write failed");
    assert!(
        matches!(error.downcast_ref::<sqlx::Error>(), Some(sqlx::Error::Database(error)) if error.constraint() == Some("interrupt_effect")),
        "the consumer reached the business write"
    );
    let claimed: i64 = sqlx::query_scalar("SELECT count(*) FROM approval_inbox")
        .fetch_one(&pool)
        .await?;
    assert_eq!(claimed, 0, "a failed projection must release its inbox entry");
    sqlx::query("ALTER TABLE approval_totals DROP CONSTRAINT interrupt_effect")
        .execute(&pool)
        .await?;
    drop(worker);
    // Restart immediately, while the failed delivery is awaiting redelivery.
    // A short empty pull alone does not mean that the durable is caught up.
    let restarted = timeout(
        Duration::from_secs(20),
        Command::new(env!("CARGO_BIN_EXE_claims-events"))
            .env_clear()
            .env("CLAIMS_POSTGRES_URL", &database)
            .env("CLAIMS_NATS_URL", &broker)
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    assert!(restarted.status.success(), "worker restart");
    let report = String::from_utf8(restarted.stdout)?;
    assert!(
        report.trim() == "JetStream published=0 applied=1 duplicates=1",
        "a restart must wait for the pending delivery and process both copies, got {report}"
    );
    let worker = ApprovalStream::connect(&broker).await?;
    assert!(
        worker.consume_one(&pool).await?.is_none(),
        "both deliveries acknowledged"
    );
    let inbox: Vec<(String, String, Value)> = sqlx::query_as("SELECT source, event_id, actor FROM approval_inbox")
        .fetch_all(&pool)
        .await?;
    assert_eq!(inbox.len(), 1);
    let (source, id, history) = &inbox[0];
    assert_eq!(original["source"], *source);
    assert_eq!(original["id"], *id);
    assert_eq!(
        *history,
        json!({"sub":"alice","act":{"sub":"workflow","act":{"sub":"assistant"}}})
    );
    let total: i64 = sqlx::query_scalar("SELECT approvals FROM approval_totals WHERE document_id = 'budget'")
        .fetch_one(&pool)
        .await?;
    assert_eq!(total, 1, "retries and redelivery must not repeat the business effect");
    writeln!(io::stdout(), "JetStream acknowledged two copies of {source} / {id}. After rollback and restart, budget has {total} approval. Actor {history}")?;
    Ok(())
}
