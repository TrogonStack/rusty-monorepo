//! Direct and delegated approval with SpiceDB and a PostgreSQL outbox.

pub mod outbox;

use axum::Router;
use sqlx::PgPool;
use trogon_claims::DynamicClaims;
use trogon_claims_middleware::{BearerAuth, BearerVerifier};
use trogon_claims_spicedb::SpiceDb;

pub fn routes<V: BearerVerifier<Claims = DynamicClaims>>(
    _auth: BearerAuth<V>,
    _permissions: SpiceDb,
    _pool: PgPool,
) -> Router {
    Router::new()
}
