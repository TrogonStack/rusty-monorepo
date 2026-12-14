//! Write the approval and its attributed CloudEvent to one PostgreSQL transaction.

use std::future::Future;
use std::io;

use serde_json::{json, Value};
use sqlx::PgPool;
use thiserror::Error;
use trogon_claims::ObjectId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Actor {
    User { id: ObjectId },
    OnBehalfOf { service: ObjectId, user: ObjectId },
}

impl Actor {
    fn user(&self) -> &ObjectId {
        match self {
            Self::User { id } => id,
            Self::OnBehalfOf { user, .. } => user,
        }
    }

    fn attribution(&self) -> Value {
        let user = json!({"kind": "user", "id": self.user().as_str()});
        match self {
            Self::User { .. } => user,
            Self::OnBehalfOf { service, .. } => json!({
                "kind": "service",
                "id": service.as_str(),
                "on_behalf_of": user,
            }),
        }
    }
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
    let event = json!({
        "specversion": "1.0",
        "id": id,
        "source": "urn:example:documents",
        "type": "example.document.approved.v1",
        "subject": format!("document:{document}"),
        "datacontenttype": "application/json",
        "data": {"document_id": document.as_str(), "actor": actor.attribution()},
    });
    sqlx::query("INSERT INTO outbox (id, event) VALUES ($1::text::uuid, $2)")
        .bind(id)
        .bind(event)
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

pub async fn deliver_one<F, Fut>(_pool: &PgPool, _publish: F) -> Result<bool, RelayError>
where
    F: FnOnce(Value) -> Fut,
    Fut: Future<Output = io::Result<()>>,
{
    Ok(false)
}
