//! Relay approved documents through JetStream to an idempotent PostgreSQL projection.

use sqlx::PgPool;

use super::outbox::RelayError;

type WorkerResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct ApprovalStream;

pub struct Receipt {
    pub document_id: String,
    pub applied: bool,
}

pub async fn initialize(_pool: &PgPool) -> Result<(), sqlx::Error> {
    Ok(())
}

impl ApprovalStream {
    pub async fn connect(_url: &str) -> WorkerResult<Self> {
        Ok(Self)
    }

    pub async fn publish_one(&self, _pool: &PgPool) -> Result<bool, RelayError> {
        Ok(false)
    }

    pub async fn consume_one(&self, _pool: &PgPool) -> WorkerResult<Option<Receipt>> {
        Ok(None)
    }
}
