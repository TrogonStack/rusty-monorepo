use super::{lock, MessageSender, MockError, MockSubscription, RecordedMessage};
use async_nats::client::{SubscribeError, SubscribeErrorKind};
use async_nats::{HeaderMap, Message};
use bytes::Bytes;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// Records publishes and subscriptions. Requests always fail; use [`super::AdvancedMockNatsClient`] for those.
#[derive(Clone, Debug, Default)]
pub struct MockNatsClient {
    pub(super) published: Arc<Mutex<Vec<RecordedMessage>>>,
    pub(super) subscribed_subjects: Arc<Mutex<Vec<String>>>,
    pub(super) queue_subscriptions: Arc<Mutex<Vec<(String, String)>>>,
    pub(super) subscriptions: Arc<Mutex<VecDeque<mpsc::UnboundedReceiver<Message>>>>,
}

impl MockNatsClient {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a subscription for the next `subscribe` or `queue_subscribe`, plain or queue group,
    /// in the order the subscriptions are made. A subscription made with none queued fails.
    pub fn inject_messages(&self) -> MessageSender {
        let (sender, receiver) = mpsc::unbounded_channel();
        lock(&self.subscriptions).push_back(receiver);
        sender
    }

    /// Every publish, in order.
    pub fn published(&self) -> Vec<RecordedMessage> {
        lock(&self.published).clone()
    }

    /// The subject of every publish, in order.
    pub fn published_messages(&self) -> Vec<String> {
        lock(&self.published).iter().map(|m| m.subject.clone()).collect()
    }

    pub fn published_payloads(&self) -> Vec<Bytes> {
        lock(&self.published).iter().map(|m| m.payload.clone()).collect()
    }

    pub fn published_headers(&self) -> Vec<HeaderMap> {
        lock(&self.published).iter().map(|m| m.headers.clone()).collect()
    }

    /// The subject of every plain subscription, in order.
    pub fn subscribed_to(&self) -> Vec<String> {
        lock(&self.subscribed_subjects).clone()
    }

    /// The `(subject, queue_group)` of every queue subscription, in order.
    pub fn queue_subscribed_to(&self) -> Vec<(String, String)> {
        lock(&self.queue_subscriptions).clone()
    }

    pub(super) fn next_subscription(&self, operation: &str) -> Result<MockSubscription, SubscribeError> {
        match lock(&self.subscriptions).pop_front() {
            Some(receiver) => Ok(MockSubscription { receiver }),
            None => Err(SubscribeError::with_source(
                SubscribeErrorKind::Other,
                MockError(format!("mock: no subscription injected for {operation}")),
            )),
        }
    }
}
