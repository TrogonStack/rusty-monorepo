//! Write the approval and its attributed CloudEvent to one PostgreSQL transaction.

use sqlx::PgPool;
use thiserror::Error;
use trogon_claims::ObjectId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Actor {
    User { id: ObjectId },
    OnBehalfOf { service: ObjectId, user: ObjectId },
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

pub async fn approve(_pool: &PgPool, _document: &ObjectId, _actor: &Actor) -> Result<(), ApprovalError> {
    Err(ApprovalError::Conflict)
}
