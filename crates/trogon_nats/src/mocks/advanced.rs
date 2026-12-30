use super::{lock, DelayedPublish, MessageSender, MockNatsClient, MockResponse, RecordedMessage};
use async_nats::HeaderMap;
use bytes::Bytes;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

/// [`MockNatsClient`] plus canned request replies, scripted failures, and publishes that hang or lag.
///
/// Every `fail_*` and `hang_*` switch applies to the next matching call only, then resets.
#[derive(Clone, Default)]
pub struct AdvancedMockNatsClient {
    pub(super) base: MockNatsClient,
    pub(super) requests: Arc<Mutex<Vec<RecordedMessage>>>,
    pub(super) request_responses: Arc<Mutex<std::collections::HashMap<String, MockResponse>>>,
    pub(super) fail_request: Arc<Mutex<bool>>,
    pub(super) hang_request: Arc<Mutex<bool>>,
    pub(super) hang_publish: Arc<Mutex<bool>>,
    pub(super) publish_fail_count: Arc<Mutex<u32>>,
    pub(super) publish_delay: Arc<Mutex<Option<DelayedPublish>>>,
    pub(super) flush_fail_count: Arc<Mutex<u32>>,
}

impl AdvancedMockNatsClient {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fail_next_flush(&self) {
        *lock(&self.flush_fail_count) = 1;
    }

    pub fn fail_next_publish(&self) {
        *lock(&self.publish_fail_count) = 1;
    }

    /// Fails the next `n` publishes, for exhausting a caller's retries.
    pub fn fail_publish_count(&self, n: u32) {
        *lock(&self.publish_fail_count) = n;
    }

    /// Keeps the next publish to `subject` pending for a second while a test observes unfinished
    /// background work. The receiver resolves once that publish has started.
    pub fn delay_next_publish_to(&self, subject: &str) -> oneshot::Receiver<()> {
        let (entered, receiver) = oneshot::channel();
        *lock(&self.publish_delay) = Some(DelayedPublish {
            subject: subject.to_owned(),
            entered,
        });
        receiver
    }

    /// Answers requests to `subject` with `response` and no headers.
    pub fn set_response(&self, subject: &str, response: Bytes) {
        self.set_response_with_headers(subject, HeaderMap::new(), response);
    }

    /// Answers requests to `subject` with `response` and `headers`.
    pub fn set_response_with_headers(&self, subject: &str, headers: HeaderMap, response: Bytes) {
        lock(&self.request_responses).insert(
            subject.to_owned(),
            MockResponse {
                headers,
                payload: response,
            },
        );
    }

    pub fn clear_responses(&self) {
        lock(&self.request_responses).clear();
    }

    pub fn fail_next_request(&self) {
        *lock(&self.fail_request) = true;
    }

    /// The next request never completes.
    pub fn hang_next_request(&self) {
        *lock(&self.hang_request) = true;
    }

    /// The next publish never completes.
    pub fn hang_next_publish(&self) {
        *lock(&self.hang_publish) = true;
    }

    pub fn inject_messages(&self) -> MessageSender {
        self.base.inject_messages()
    }

    pub fn published(&self) -> Vec<RecordedMessage> {
        self.base.published()
    }

    pub fn published_messages(&self) -> Vec<String> {
        self.base.published_messages()
    }

    pub fn published_payloads(&self) -> Vec<Bytes> {
        self.base.published_payloads()
    }

    pub fn published_headers(&self) -> Vec<HeaderMap> {
        self.base.published_headers()
    }

    /// Every request, in order.
    pub fn requested(&self) -> Vec<RecordedMessage> {
        lock(&self.requests).clone()
    }

    pub fn requested_headers(&self) -> Vec<HeaderMap> {
        lock(&self.requests).iter().map(|m| m.headers.clone()).collect()
    }

    pub fn requested_payloads(&self) -> Vec<Bytes> {
        lock(&self.requests).iter().map(|m| m.payload.clone()).collect()
    }

    pub fn subscribed_to(&self) -> Vec<String> {
        self.base.subscribed_to()
    }

    pub fn queue_subscribed_to(&self) -> Vec<(String, String)> {
        self.base.queue_subscribed_to()
    }
}
