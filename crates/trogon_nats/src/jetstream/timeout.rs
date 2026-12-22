//! Bounding a JetStream call.

use std::future::Future;
use std::time::Duration;

/// An operation did not finish within its deadline.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{operation} timed out after {limit:?}")]
pub struct TimedOut {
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
/// [`TimedOut`] when `limit` elapses first.
pub async fn with_timeout<T>(
    operation: &'static str,
    limit: Duration,
    future: impl Future<Output = T>,
) -> Result<T, TimedOut> {
    tokio::time::timeout(limit, future)
        .await
        .map_err(|_| TimedOut { operation, limit })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn returns_the_value_when_in_time() {
        let value = with_timeout("op", Duration::from_secs(1), async { 7 }).await;
        assert_eq!(value, Ok(7));
    }

    #[tokio::test(start_paused = true)]
    async fn reports_the_operation_when_late() {
        let value = with_timeout("kv.get", Duration::from_secs(1), std::future::pending::<()>()).await;
        assert_eq!(
            value,
            Err(TimedOut {
                operation: "kv.get",
                limit: Duration::from_secs(1)
            })
        );
    }
}
