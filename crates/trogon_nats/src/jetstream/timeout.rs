//! Bounding a JetStream call.

use std::future::Future;
use std::time::Duration;

/// An operation did not finish within its deadline.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{operation} timed out after {limit:?}")]
pub struct TimedOutError {
    pub operation: &'static str,
    pub limit: Duration,
}

/// Run `future`, giving up after `limit`. `operation` names the call in the error.
///
/// Dropping the future cancels it client-side only; a request the server already
/// received still takes effect, so do not use this to guard a write whose
/// outcome you must know.
///
/// # Errors
///
/// [`TimedOutError`] when `limit` elapses first.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "tokio's Elapsed is a unit marker with no data; the operation and limit that TimedOutError records are the whole cause."
    )
)]
pub async fn with_timeout<T>(
    operation: &'static str,
    limit: Duration,
    future: impl Future<Output = T>,
) -> Result<T, TimedOutError> {
    tokio::time::timeout(limit, future)
        .await
        .map_err(|_| TimedOutError { operation, limit })
}
