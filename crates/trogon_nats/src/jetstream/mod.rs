//! JetStream helpers: error classification, idempotent provisioning of streams,
//! KV buckets and object stores, and call timeouts.
//!
//! Enabled by the `jetstream` feature.
//!
//! # Classifying errors
//!
//! [`errors`] answers "did the server say not found / already exists / lost the
//! revision race" from the async-nats error you already hold:
//!
//! ```
//! use trogon_nats::jetstream::errors::WrongLastRevision;
//!
//! fn retry_on_conflict(error: &async_nats::jetstream::kv::UpdateError) -> bool {
//!     error.is_wrong_last_revision()
//! }
//! ```
//!
//! # Provisioning
//!
//! ```no_run
//! # async fn run(js: async_nats::jetstream::Context) -> Result<(), Box<dyn std::error::Error>> {
//! use async_nats::jetstream::kv;
//! use trogon_nats::jetstream::{ensure_kv, DriftPolicy, EnsureOptions};
//!
//! let bucket = ensure_kv(
//!     &js,
//!     kv::Config { bucket: "settings".into(), history: 1, ..Default::default() },
//!     &EnsureOptions::new(DriftPolicy::Fail),
//! )
//! .await?;
//! # drop(bucket);
//! # Ok(())
//! # }
//! ```

mod context;
pub mod drift;
pub mod ensure;
pub mod errors;
#[cfg(any(test, feature = "test-support"))]
pub mod mocks;
pub mod names;
pub mod provision;
pub mod timeout;

pub use context::ContextError;
pub use drift::{FieldDrift, Fields, StreamField};
pub use ensure::{
    ensure_kv, ensure_object_store, ensure_stream, DriftPolicy, EnsureError, EnsureOptions, Ensured, Outcome,
};
pub use names::{kv_bucket_name, kv_stream_name, object_store_bucket_name, object_store_stream_name};
pub use provision::{CreateOutcome, Existing, KeyValueProvisioner, ObjectStoreProvisioner, StreamProvisioner};
pub use timeout::{with_timeout, TimedOut};
