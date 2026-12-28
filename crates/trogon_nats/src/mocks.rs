//! Deterministic doubles of the [`client`](crate::client) traits, for tests that need no server.
//!
//! [`MockNatsClient`] records what is published and subscribed to and hands out subscriptions the
//! test feeds by hand. [`AdvancedMockNatsClient`] adds canned request replies and scripted
//! failures. Neither touches the network or a clock.

use crate::client::{FlushClient, PublishClient, QueueSubscribeClient, RequestClient, SubscribeClient};
use async_nats::client::SubscribeError;
use async_nats::subject::ToSubject;
use async_nats::{HeaderMap, Message, Request};
use bytes::Bytes;
use std::sync::{Mutex, MutexGuard};
use tokio::sync::{mpsc, oneshot};

mod advanced;
mod client;
mod error;
mod recorded_message;
mod subscription;

pub use advanced::AdvancedMockNatsClient;
pub use client::MockNatsClient;
pub use error::MockError;
pub use recorded_message::RecordedMessage;
pub use subscription::MockSubscription;

/// The sending half of a subscription made by a mock; see [`MockNatsClient::inject_messages`].
pub type MessageSender = mpsc::UnboundedSender<Message>;

/// Locks a mutex. A poisoned one means a test thread panicked mid-update, so this panics too.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().expect("mock state poisoned by a panicking test thread")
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
