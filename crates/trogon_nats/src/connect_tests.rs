use super::*;
use async_nats::{ClientError, ServerError};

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
