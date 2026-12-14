//! Write the approval and its attributed CloudEvent to one PostgreSQL transaction.

use std::future::Future;
use std::io;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use sqlx::types::Json;
use sqlx::PgPool;
use thiserror::Error;
use tokio::time::timeout;
use trogon_claims::ObjectId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Actor {
    User {
        id: ObjectId,
    },
    OnBehalfOf {
        service: ObjectId,
        user: ObjectId,
        history: Vec<Option<ObjectId>>,
    },
}

impl Actor {
    pub(super) fn user(&self) -> &ObjectId {
        match self {
            Self::User { id } => id,
            Self::OnBehalfOf { user, .. } => user,
        }
    }

    fn attribution(&self) -> Attribution<'_> {
        let act = match self {
            Self::User { .. } => None,
            Self::OnBehalfOf { service, history, .. } => {
                let mut prior = None;
                for id in history.iter().rev() {
                    prior = Some(Box::new(Attribution {
                        sub: id.as_ref().map(ObjectId::as_str),
                        act: prior,
                    }));
                }
                Some(Box::new(Attribution {
                    sub: Some(service.as_str()),
                    act: prior,
                }))
            }
        };
        Attribution {
            sub: Some(self.user().as_str()),
            act,
        }
    }
}

#[derive(Serialize)]
struct Attribution<'a> {
    sub: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    act: Option<Box<Attribution<'a>>>,
}

#[derive(Serialize)]
struct DocumentApproved<'a> {
    document_id: &'a str,
    actor: Attribution<'a>,
}

#[derive(Serialize)]
struct CloudEvent<'a> {
    specversion: &'static str,
    id: &'a str,
    source: &'static str,
    r#type: &'static str,
    subject: String,
    datacontenttype: &'static str,
    data: DocumentApproved<'a>,
}

#[derive(Debug, Error)]
pub enum ApprovalError {
    #[error("the author cannot approve their own document")]
    Forbidden,
    #[error("document not found")]
    NotFound,
    #[error("document is no longer pending")]
    Conflict,
    #[error("approval storage unavailable")]
    Storage(#[from] sqlx::Error),
}

pub async fn initialize(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(include_str!("schema.sql")).execute(pool).await?;
    Ok(())
}

/// Call after authorizing the resolved actor. Check mutable document rules
/// under the same row lock as the status transition.
pub async fn approve(pool: &PgPool, document: &ObjectId, actor: &Actor) -> Result<(), ApprovalError> {
    let mut tx = pool.begin().await?;
    let (author, status): (String, String) =
        sqlx::query_as("SELECT author_id, status FROM documents WHERE id = $1 FOR UPDATE")
            .bind(document.as_str())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ApprovalError::NotFound)?;
    if author == actor.user().as_str() {
        return Err(ApprovalError::Forbidden);
    }
    if status != "pending" {
        return Err(ApprovalError::Conflict);
    }

    let id: String =
        sqlx::query_scalar("UPDATE documents SET status = 'approved' WHERE id = $1 RETURNING gen_random_uuid()::text")
            .bind(document.as_str())
            .fetch_one(&mut *tx)
            .await?;
    let event = CloudEvent {
        specversion: "1.0",
        id: &id,
        source: "urn:example:documents",
        r#type: "example.document.approved.v2",
        subject: format!("document:{document}"),
        datacontenttype: "application/json",
        data: DocumentApproved {
            document_id: document.as_str(),
            actor: actor.attribution(),
        },
    };
    sqlx::query("INSERT INTO outbox (id, event) VALUES ($1::text::uuid, $2)")
        .bind(&id)
        .bind(Json(event))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, Error)]
pub enum RelayError {
    #[error("outbox storage unavailable")]
    Storage(#[from] sqlx::Error),
    #[error("event publication failed")]
    Publish(#[from] io::Error),
    #[error("event publication exceeded its deadline")]
    Timeout(#[from] tokio::time::error::Elapsed),
}

/// Deliver at most one CloudEvent. The publisher must wait for acknowledgement.
/// A crash between acknowledgement and commit can repeat a delivery. Consumers
/// should deduplicate by CloudEvents source and ID.
pub async fn deliver_one<F, Fut>(pool: &PgPool, publish: F) -> Result<bool, RelayError>
where
    F: FnOnce(Value) -> Fut,
    Fut: Future<Output = io::Result<()>>,
{
    let mut tx = pool.begin().await?;
    let next: Option<(String, Value)> = sqlx::query_as(
        "SELECT id::text, event FROM outbox
         WHERE delivered_at IS NULL
         ORDER BY created_at, id LIMIT 1 FOR UPDATE SKIP LOCKED",
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, event)) = next else {
        tx.commit().await?;
        return Ok(false);
    };

    // Bound the time a publisher may hold the row lock and database connection.
    let receipt = timeout(Duration::from_secs(5), publish(event))
        .await
        .map_err(RelayError::Timeout)
        .and_then(|result| result.map_err(RelayError::Publish));
    if let Err(error) = receipt {
        tx.rollback().await?;
        return Err(error);
    }

    sqlx::query("UPDATE outbox SET delivered_at = clock_timestamp() WHERE id = $1::text::uuid")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}
