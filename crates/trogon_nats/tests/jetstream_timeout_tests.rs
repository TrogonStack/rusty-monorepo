#![cfg(feature = "jetstream")]
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use trogon_nats::jetstream::with_timeout;

#[tokio::test(start_paused = true)]
async fn returns_the_value_when_in_time() {
    let value = with_timeout("op", Duration::from_secs(1), async { 7 }).await;
    assert_eq!(value, Ok(7));
}

#[tokio::test(start_paused = true)]
async fn reports_the_operation_when_late() {
    let value = with_timeout("kv.get", Duration::from_secs(1), std::future::pending::<()>()).await;
    let error = value.expect_err("the pending operation must time out");
    assert_eq!(error.operation, "kv.get");
    assert_eq!(error.limit, Duration::from_secs(1));
    assert!(std::error::Error::source(&error)
        .expect("the timeout source must be retained")
        .is::<tokio::time::error::Elapsed>());
}
