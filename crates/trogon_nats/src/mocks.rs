//! Deterministic doubles of the [`client`](crate::client) traits, for tests that need no server.
//!
//! [`MockNatsClient`] records what is published and subscribed to and hands out subscriptions the
//! test feeds by hand. [`AdvancedMockNatsClient`] adds canned request replies and scripted
//! failures. Neither touches the network or a clock.

use crate::client::{FlushClient, PublishClient, QueueSubscribeClient, RequestClient, SubscribeClient};
use async_nats::client::{SubscribeError, SubscribeErrorKind};
use async_nats::subject::ToSubject;
use async_nats::{HeaderMap, Message, Request};
use bytes::Bytes;
use futures_core::Stream;
use std::collections::{HashMap, VecDeque};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};
use tokio::sync::{mpsc, oneshot};

/// The error every mock operation reports.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct MockError(pub String);

/// The sending half of a subscription made by a mock; see [`MockNatsClient::inject_messages`].
pub type MessageSender = mpsc::UnboundedSender<Message>;

/// The subscription a mock hands out. It ends when its [`MessageSender`] is dropped.
#[derive(Debug)]
pub struct MockSubscription {
    receiver: mpsc::UnboundedReceiver<Message>,
}

impl Stream for MockSubscription {
    type Item = Message;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Message>> {
        self.receiver.poll_recv(cx)
    }
}

/// A message a mock saw published or requested.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedMessage {
    pub subject: String,
    pub headers: HeaderMap,
    pub payload: Bytes,
}

/// Locks a mutex. A poisoned one means a test thread panicked mid-update, so this panics too.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().expect("mock state poisoned by a panicking test thread")
}

/// Records publishes and subscriptions. Requests always fail; use [`AdvancedMockNatsClient`] for those.
#[derive(Clone, Debug, Default)]
pub struct MockNatsClient {
    published: Arc<Mutex<Vec<RecordedMessage>>>,
    subscribed_subjects: Arc<Mutex<Vec<String>>>,
    queue_subscriptions: Arc<Mutex<Vec<(String, String)>>>,
    subscriptions: Arc<Mutex<VecDeque<mpsc::UnboundedReceiver<Message>>>>,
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

    fn next_subscription(&self, operation: &str) -> Result<MockSubscription, SubscribeError> {
        match lock(&self.subscriptions).pop_front() {
            Some(receiver) => Ok(MockSubscription { receiver }),
            None => Err(SubscribeError::with_source(
                SubscribeErrorKind::Other,
                MockError(format!("mock: no subscription injected for {operation}")),
            )),
        }
    }
}

#[derive(Clone)]
struct MockResponse {
    headers: HeaderMap,
    payload: Bytes,
}

struct DelayedPublish {
    subject: String,
    entered: oneshot::Sender<()>,
}

/// [`MockNatsClient`] plus canned request replies, scripted failures, and publishes that hang or lag.
///
/// Every `fail_*` and `hang_*` switch applies to the next matching call only, then resets.
#[derive(Clone, Default)]
pub struct AdvancedMockNatsClient {
    base: MockNatsClient,
    requests: Arc<Mutex<Vec<RecordedMessage>>>,
    request_responses: Arc<Mutex<HashMap<String, MockResponse>>>,
    fail_request: Arc<Mutex<bool>>,
    hang_request: Arc<Mutex<bool>>,
    hang_publish: Arc<Mutex<bool>>,
    publish_fail_count: Arc<Mutex<u32>>,
    publish_delay: Arc<Mutex<Option<DelayedPublish>>>,
    flush_fail_count: Arc<Mutex<u32>>,
}

impl std::fmt::Debug for AdvancedMockNatsClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdvancedMockNatsClient")
            .field("base", &self.base)
            .field("configured_responses", &lock(&self.request_responses).len())
            .field("fail_request", &self.fail_request)
            .field("hang_request", &self.hang_request)
            .field("hang_publish", &self.hang_publish)
            .field("publish_fail_count", &self.publish_fail_count)
            .field("flush_fail_count", &self.flush_fail_count)
            .finish()
    }
}

/// Takes a one-shot switch: true once after it was set.
fn take_flag(flag: &Mutex<bool>) -> bool {
    std::mem::take(&mut *lock(flag))
}

/// Takes one unit off a failure counter; true while it had any.
fn take_count(count: &Mutex<u32>) -> bool {
    let mut count = lock(count);
    if *count > 0 {
        *count -= 1;
        true
    } else {
        false
    }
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

impl SubscribeClient for MockNatsClient {
    type SubscribeError = SubscribeError;
    type Subscription = MockSubscription;

    async fn subscribe<S: ToSubject + Send>(&self, subject: S) -> Result<MockSubscription, SubscribeError> {
        lock(&self.subscribed_subjects).push(subject.to_subject().to_string());
        self.next_subscription("subscribe")
    }
}

impl QueueSubscribeClient for MockNatsClient {
    type QueueSubscribeError = SubscribeError;
    type QueueSubscription = MockSubscription;

    async fn queue_subscribe<S: ToSubject + Send>(
        &self,
        subject: S,
        queue_group: String,
    ) -> Result<MockSubscription, SubscribeError> {
        lock(&self.queue_subscriptions).push((subject.to_subject().to_string(), queue_group));
        self.next_subscription("queue_subscribe")
    }
}

impl RequestClient for MockNatsClient {
    type RequestError = MockError;

    async fn request_with_headers<S: ToSubject + Send>(
        &self,
        _subject: S,
        _headers: HeaderMap,
        _payload: Bytes,
    ) -> Result<Message, MockError> {
        Err(MockError("mock: request not implemented".to_owned()))
    }

    async fn send_request<S: ToSubject + Send>(&self, _subject: S, _request: Request) -> Result<Message, MockError> {
        Err(MockError("mock: request not implemented".to_owned()))
    }
}

impl PublishClient for MockNatsClient {
    type PublishError = MockError;

    async fn publish_with_headers<S: ToSubject + Send>(
        &self,
        subject: S,
        headers: HeaderMap,
        payload: Bytes,
    ) -> Result<(), MockError> {
        lock(&self.published).push(RecordedMessage {
            subject: subject.to_subject().to_string(),
            headers,
            payload,
        });
        Ok(())
    }
}

impl FlushClient for MockNatsClient {
    type FlushError = MockError;

    async fn flush(&self) -> Result<(), MockError> {
        Ok(())
    }
}

impl SubscribeClient for AdvancedMockNatsClient {
    type SubscribeError = SubscribeError;
    type Subscription = MockSubscription;

    async fn subscribe<S: ToSubject + Send>(&self, subject: S) -> Result<MockSubscription, SubscribeError> {
        self.base.subscribe(subject).await
    }
}

impl QueueSubscribeClient for AdvancedMockNatsClient {
    type QueueSubscribeError = SubscribeError;
    type QueueSubscription = MockSubscription;

    async fn queue_subscribe<S: ToSubject + Send>(
        &self,
        subject: S,
        queue_group: String,
    ) -> Result<MockSubscription, SubscribeError> {
        self.base.queue_subscribe(subject, queue_group).await
    }
}

impl RequestClient for AdvancedMockNatsClient {
    type RequestError = MockError;

    async fn request_with_headers<S: ToSubject + Send>(
        &self,
        subject: S,
        headers: HeaderMap,
        payload: Bytes,
    ) -> Result<Message, MockError> {
        let subject = subject.to_subject().to_string();
        lock(&self.requests).push(RecordedMessage {
            subject: subject.clone(),
            headers,
            payload,
        });
        if take_flag(&self.hang_request) {
            std::future::pending::<()>().await;
        }
        if take_flag(&self.fail_request) {
            return Err(MockError("simulated request failure".to_owned()));
        }
        let response = lock(&self.request_responses).get(&subject).cloned();
        match response {
            Some(response) => Ok(Message {
                subject: subject.into(),
                reply: None,
                length: response.payload.len(),
                payload: response.payload,
                headers: Some(response.headers),
                status: None,
                description: None,
            }),
            None => Err(MockError(format!("no response configured for subject: {subject}"))),
        }
    }

    async fn send_request<S: ToSubject + Send>(&self, subject: S, request: Request) -> Result<Message, MockError> {
        let inbox = request.inbox.clone();
        let mut response = RequestClient::request_with_headers(
            self,
            subject,
            request.headers.unwrap_or_default(),
            request.payload.unwrap_or_default(),
        )
        .await?;
        if let Some(inbox) = inbox {
            response.subject = inbox.into();
        }
        Ok(response)
    }
}

impl PublishClient for AdvancedMockNatsClient {
    type PublishError = MockError;

    async fn publish_with_headers<S: ToSubject + Send>(
        &self,
        subject: S,
        headers: HeaderMap,
        payload: Bytes,
    ) -> Result<(), MockError> {
        let delayed = {
            let mut pending = lock(&self.publish_delay);
            if pending
                .as_ref()
                .is_some_and(|delay| delay.subject == subject.to_subject().as_str())
            {
                pending.take()
            } else {
                None
            }
        };
        if let Some(delay) = delayed {
            let _ = delay.entered.send(());
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        if take_flag(&self.hang_publish) {
            std::future::pending::<()>().await;
        }
        if take_count(&self.publish_fail_count) {
            return Err(MockError("simulated publish failure".to_owned()));
        }
        self.base.publish_with_headers(subject, headers, payload).await
    }
}

impl FlushClient for AdvancedMockNatsClient {
    type FlushError = MockError;

    async fn flush(&self) -> Result<(), MockError> {
        if take_count(&self.flush_fail_count) {
            return Err(MockError("simulated flush failure".to_owned()));
        }
        self.base.flush().await
    }
}
