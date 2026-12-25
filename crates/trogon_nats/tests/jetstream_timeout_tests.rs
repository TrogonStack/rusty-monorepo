#![cfg(feature = "jetstream")]
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use trogon_nats::jetstream::{with_timeout, TimedOutError};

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
        Err(TimedOutError {
            operation: "kv.get",
            limit: Duration::from_secs(1)
        })
    );
}
