use async_nats::HeaderMap;
use bytes::Bytes;

/// A message a mock saw published or requested.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedMessage {
    pub subject: String,
    pub headers: HeaderMap,
    pub payload: Bytes,
}
