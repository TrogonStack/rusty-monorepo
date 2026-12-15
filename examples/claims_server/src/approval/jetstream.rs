//! Relay approved documents through JetStream to an idempotent PostgreSQL projection.

mod constants;

use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use async_nats::jetstream::consumer::{pull, AckPolicy, DeliverPolicy, PullConsumer};
use async_nats::jetstream::message::PublishMessage;
use async_nats::jetstream::stream::{Config, DiscardPolicy, RetentionPolicy, StorageType};
use async_nats::jetstream::{self, Context};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::Value;
use sqlx::PgPool;
use tokio::time::timeout;

use super::outbox::{deliver_one, RelayError};

use self::constants::{ACK_WAIT, DEADLINE, DURABLE, MAX_BYTES, STREAM, SUBJECT};

type WorkerResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A dedicated local work queue and its durable projection consumer.
pub struct ApprovalStream {
    context: Context,
    consumer: PullConsumer,
}

/// A confirmed delivery. A duplicate is acknowledged without incrementing the total.
pub struct Receipt {
    pub document_id: String,
    pub applied: bool,
}

/// Create the consumer's tables in its own database or the demo database.
pub async fn initialize(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(include_str!("inbox.sql")).execute(pool).await?;
    Ok(())
}

impl ApprovalStream {
    /// Provision the demo queue once, then reuse it across restarts.
    /// Supply a dedicated JetStream server at a loopback IP and explicit port.
    pub async fn connect(url: &str) -> WorkerResult<Self> {
        let address: SocketAddr = url
            .strip_prefix("nats://")
            .ok_or("expected a local NATS URL")?
            .parse()?;
        if !address.ip().is_loopback() || address.port() == 0 {
            return Err("expected a loopback NATS listener".into());
        }
        timeout(DEADLINE, Self::provision(url)).await?
    }

    async fn provision(url: &str) -> WorkerResult<Self> {
        let client = async_nats::ConnectOptions::new()
            .ignore_discovered_servers()
            .connect(url)
            .await?;
        let context = jetstream::new(client);
        let stream = context
            .get_or_create_stream(Config {
                name: STREAM.into(),
                subjects: vec![SUBJECT.into()],
                max_bytes: MAX_BYTES,
                retention: RetentionPolicy::WorkQueue,
                discard: DiscardPolicy::New,
                storage: StorageType::File,
                ..Default::default()
            })
            .await?;
        let queue = &stream.cached_info().config;
        if queue.subjects != [SUBJECT]
            || queue.max_bytes != MAX_BYTES
            || queue.retention != RetentionPolicy::WorkQueue
            || queue.discard != DiscardPolicy::New
            || queue.storage != StorageType::File
            || !queue.max_age.is_zero()
            || queue.no_ack
        {
            return Err("incompatible approval stream".into());
        }
        let consumer = stream
            .get_or_create_consumer(
                DURABLE,
                pull::Config {
                    durable_name: Some(DURABLE.into()),
                    filter_subject: SUBJECT.into(),
                    ack_policy: AckPolicy::Explicit,
                    ack_wait: ACK_WAIT,
                    max_ack_pending: 1,
                    ..Default::default()
                },
            )
            .await?;
        let settings = &consumer.cached_info().config;
        if settings.durable_name.as_deref() != Some(DURABLE)
            || settings.filter_subject != SUBJECT
            || settings.ack_policy != AckPolicy::Explicit
            || settings.deliver_policy != DeliverPolicy::All
            || settings.ack_wait != ACK_WAIT
            || settings.max_ack_pending != 1
            || settings.max_deliver > 0
        {
            return Err("incompatible approval consumer".into());
        }
        Ok(Self { context, consumer })
    }

    /// Mark the row delivered only after JetStream confirms storage.
    pub async fn publish_one(&self, pool: &PgPool) -> Result<bool, RelayError> {
        deliver_one(pool, |event| async move {
            let message = PublishMessage::build()
                .expected_stream(STREAM)
                .header("Content-Type", "application/cloudevents+json")
                .payload(serde_json::to_vec(&event)?.into());
            let pending = self
                .context
                .send_publish(SUBJECT, message)
                .await
                .map_err(io::Error::other)?;
            let ack = pending.await.map_err(io::Error::other)?;
            if ack.stream != STREAM || ack.sequence == 0 {
                return Err(io::Error::other("unexpected approval publication receipt"));
            }
            Ok(())
        })
        .await
    }

    /// Check the durable consumer after an empty pull. A previous worker
    /// may have left a delivery that is still inside its acknowledgement window.
    pub async fn has_pending_deliveries(&self) -> WorkerResult<bool> {
        let state = timeout(DEADLINE, self.consumer.get_info()).await??;
        Ok(state.num_pending != 0 || state.num_ack_pending != 0)
    }

    /// Wait briefly for one event. A failed write leaves it eligible for
    /// redelivery after the acknowledgement deadline.
    pub async fn consume_one(&self, pool: &PgPool) -> WorkerResult<Option<Receipt>> {
        timeout(DEADLINE, self.project_next(pool)).await?
    }

    async fn project_next(&self, pool: &PgPool) -> WorkerResult<Option<Receipt>> {
        let mut batch = self
            .consumer
            .batch()
            .max_messages(1)
            .expires(Duration::from_millis(500))
            .messages()
            .await?;
        let Some(message) = batch.next().await.transpose()? else {
            return Ok(None);
        };
        let event: Approval = serde_json::from_slice(&message.payload)?;
        let receipt = event.apply(pool).await?;
        message.double_ack().await?;
        Ok(Some(receipt))
    }
}

#[derive(Deserialize)]
struct Approval {
    specversion: String,
    r#type: String,
    source: String,
    id: String,
    subject: String,
    data: ApprovalData,
}

#[derive(Deserialize)]
struct ApprovalData {
    document_id: String,
    actor: Value,
}

impl Approval {
    async fn apply(self, pool: &PgPool) -> WorkerResult<Receipt> {
        let ApprovalData { document_id, actor } = self.data;
        if self.specversion != "1.0"
            || self.r#type != SUBJECT
            || self.source.trim().is_empty()
            || self.id.trim().is_empty()
            || document_id.trim().is_empty()
            || self.subject != format!("document:{document_id}")
            || actor.get("sub").and_then(Value::as_str).is_none_or(str::is_empty)
        {
            return Err("invalid document approval event".into());
        }

        // The inbox claim and the business write commit as a single SQL statement.
        let result = sqlx::query(
            "WITH claimed AS (
                 INSERT INTO approval_inbox (source, event_id, document_id, actor)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (source, event_id) DO NOTHING
                 RETURNING document_id
             )
             INSERT INTO approval_totals (document_id, approvals)
             SELECT document_id, 1 FROM claimed
             ON CONFLICT (document_id) DO UPDATE SET approvals = approval_totals.approvals + 1",
        )
        .bind(self.source)
        .bind(self.id)
        .bind(&document_id)
        .bind(actor)
        .execute(pool)
        .await?;
        Ok(Receipt {
            document_id,
            applied: result.rows_affected() == 1,
        })
    }
}
