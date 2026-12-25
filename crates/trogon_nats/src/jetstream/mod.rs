//! JetStream helpers: error classification and call timeouts.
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

mod constants;
pub mod errors;
pub mod timeout;

pub use timeout::{with_timeout, TimedOutError};
