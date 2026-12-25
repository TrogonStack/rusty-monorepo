#![cfg(feature = "test-support")]
#![allow(clippy::unwrap_used)]

use trogon_nats::test_support::{StartError, TEST_URL_ENV};

#[test]
fn start_error_names_every_way_out() {
    let message = StartError::NoBackend.to_string();
    assert!(message.contains(TEST_URL_ENV));
    assert!(message.contains("nats-server"));
    assert!(message.contains("test-support-docker"));
}
