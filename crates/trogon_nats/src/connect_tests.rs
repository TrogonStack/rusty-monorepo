use super::*;
use async_nats::{ClientError, ServerError};

#[test]
fn reconnect_delay_skips_the_wait_before_the_first_attempt() {
    assert_eq!(reconnect_delay(0), Duration::ZERO);
    assert_eq!(reconnect_delay(1), Duration::ZERO);
}

#[test]
fn reconnect_delay_backs_off_exponentially_up_to_the_cap() {
    assert_eq!(reconnect_delay(2).as_secs(), 4);
    assert_eq!(reconnect_delay(3).as_secs(), 8);
    assert_eq!(reconnect_delay(4).as_secs(), 16);
    assert_eq!(reconnect_delay(5).as_secs(), 30);
    assert_eq!(reconnect_delay(100).as_secs(), 30);
    assert_eq!(reconnect_delay(usize::MAX).as_secs(), 30);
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
