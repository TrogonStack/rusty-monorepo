use super::*;
use async_nats::{ClientError, ServerError};

#[test]
fn reconnect_delay_skips_the_wait_before_the_first_attempt() {
    let policy = ReconnectPolicy::default();
    assert_eq!(policy.delay(0), Duration::ZERO);
    assert_eq!(policy.delay(1), Duration::ZERO);
}

#[test]
fn reconnect_delay_backs_off_exponentially_up_to_the_cap() {
    let policy = ReconnectPolicy::default();
    assert_eq!(policy.delay(2).as_secs(), 4);
    assert_eq!(policy.delay(3).as_secs(), 8);
    assert_eq!(policy.delay(4).as_secs(), 16);
    assert_eq!(policy.delay(5).as_secs(), 30);
    assert_eq!(policy.delay(100).as_secs(), 30);
    assert_eq!(policy.delay(usize::MAX).as_secs(), 30);
}

#[test]
fn reconnect_policy_accepts_setup_specific_defaults() {
    let policy = ReconnectPolicy::new(2, Duration::from_secs(10));

    assert_eq!(policy.first_attempt_without_delay(), 2);
    assert_eq!(policy.max_delay(), Duration::from_secs(10));
    assert_eq!(policy.delay(2), Duration::ZERO);
    assert_eq!(policy.delay(3), Duration::from_secs(8));
    assert_eq!(policy.delay(4), Duration::from_secs(10));
}

#[test]
fn log_event_handles_every_variant() {
    log_event(&Event::Connected);
    log_event(&Event::Disconnected);
    log_event(&Event::ServerError(ServerError::Other("test".to_string())));
    log_event(&Event::ClientError(ClientError::Other("test".to_string())));
    log_event(&Event::SlowConsumer(42));
    log_event(&Event::LameDuckMode);
    log_event(&Event::Closed);
    log_event(&Event::Draining);
}
