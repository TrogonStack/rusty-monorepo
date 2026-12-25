#![cfg(feature = "test-support")]
#![allow(clippy::unwrap_used)]

use async_nats::{HeaderMap, Message, Request};
use bytes::Bytes;
use futures_util::StreamExt;
use trogon_nats::client::{FlushClient, PublishClient, QueueSubscribeClient, RequestClient, SubscribeClient};
use trogon_nats::mocks::{AdvancedMockNatsClient, MockError, MockNatsClient};

fn message(subject: &str, payload: &'static [u8]) -> Message {
    Message {
        subject: subject.into(),
        reply: None,
        payload: Bytes::from_static(payload),
        headers: None,
        status: None,
        description: None,
        length: payload.len(),
    }
}

#[tokio::test]
async fn publishes_are_recorded_in_order_with_headers() {
    let client = MockNatsClient::new();
    let mut headers = HeaderMap::new();
    headers.insert("k", "v");
    client
        .publish_with_headers("a.b", headers, Bytes::from_static(b"one"))
        .await
        .unwrap();
    client
        .publish_with_headers("c", HeaderMap::new(), Bytes::from_static(b"two"))
        .await
        .unwrap();

    assert_eq!(client.published_messages(), ["a.b", "c"]);
    assert_eq!(
        client.published_payloads(),
        [Bytes::from_static(b"one"), Bytes::from_static(b"two")]
    );
    assert_eq!(client.published_headers()[0].get("k").unwrap().as_str(), "v");
}

#[tokio::test]
async fn injected_messages_reach_the_subscription_then_it_ends() {
    let client = MockNatsClient::new();
    let sender = client.inject_messages();
    let mut subscription = client.subscribe("events.>").await.unwrap();
    sender.send(message("events.x", b"hi")).unwrap();
    drop(sender);

    assert_eq!(subscription.next().await.unwrap().payload, Bytes::from_static(b"hi"));
    assert!(subscription.next().await.is_none());
    assert_eq!(client.subscribed_to(), ["events.>"]);
}

#[tokio::test]
async fn queue_subscriptions_are_recorded_and_share_the_injected_queue() {
    let client = MockNatsClient::new();
    let _sender = client.inject_messages();
    client.queue_subscribe("work", "workers".to_owned()).await.unwrap();
    assert_eq!(
        client.queue_subscribed_to(),
        [("work".to_owned(), "workers".to_owned())]
    );
}

#[tokio::test]
async fn subscribing_without_an_injected_subscription_fails() {
    let client = MockNatsClient::new();
    assert!(client.subscribe("x").await.is_err());
    assert_eq!(client.subscribed_to(), ["x"], "the attempt is still recorded");
}

#[tokio::test]
async fn basic_mock_requests_fail() {
    let client = MockNatsClient::new();
    let error = client
        .request_with_headers("x", HeaderMap::new(), Bytes::new())
        .await
        .unwrap_err();
    assert_eq!(error, MockError("mock: request not implemented".to_owned()));
}

#[tokio::test]
async fn canned_replies_answer_requests() {
    let client = AdvancedMockNatsClient::new();
    let mut headers = HeaderMap::new();
    headers.insert("h", "1");
    client.set_response_with_headers("svc", headers, Bytes::from_static(b"pong"));

    let reply = client
        .send_request(
            "svc",
            Request::new()
                .headers(HeaderMap::new())
                .payload(Bytes::from_static(b"ping"))
                .timeout(Some(std::time::Duration::from_secs(1))),
        )
        .await
        .unwrap();
    assert_eq!(reply.payload, Bytes::from_static(b"pong"));
    assert_eq!(reply.headers.unwrap().get("h").unwrap().as_str(), "1");
    assert_eq!(client.requested_payloads(), [Bytes::from_static(b"ping")]);

    client.clear_responses();
    assert!(client
        .request_with_headers("svc", HeaderMap::new(), Bytes::new())
        .await
        .is_err());
}

#[tokio::test]
async fn canned_replies_preserve_a_custom_inbox() {
    let client = AdvancedMockNatsClient::new();
    client.set_response("svc", Bytes::from_static(b"pong"));

    let reply = client
        .send_request("svc", Request::new().inbox("reply.test".to_owned()))
        .await
        .unwrap();

    assert_eq!(reply.subject, "reply.test".into());
    assert_eq!(client.requested()[0].subject, "svc");
}

#[tokio::test]
async fn scripted_failures_apply_once() {
    let client = AdvancedMockNatsClient::new();
    client.set_response("svc", Bytes::new());
    client.fail_next_request();
    assert!(client
        .request_with_headers("svc", HeaderMap::new(), Bytes::new())
        .await
        .is_err());
    assert!(client
        .request_with_headers("svc", HeaderMap::new(), Bytes::new())
        .await
        .is_ok());

    client.fail_publish_count(2);
    assert!(client
        .publish_with_headers("s", HeaderMap::new(), Bytes::new())
        .await
        .is_err());
    assert!(client
        .publish_with_headers("s", HeaderMap::new(), Bytes::new())
        .await
        .is_err());
    assert!(client
        .publish_with_headers("s", HeaderMap::new(), Bytes::new())
        .await
        .is_ok());
    assert_eq!(client.published_messages(), ["s"], "failed publishes are not recorded");

    client.fail_next_flush();
    assert!(client.flush().await.is_err());
    assert!(client.flush().await.is_ok());
}

#[tokio::test]
async fn hanging_publish_never_completes() {
    let client = AdvancedMockNatsClient::new();
    client.hang_next_publish();
    let hung = tokio::time::timeout(
        std::time::Duration::from_millis(50),
        client.publish_with_headers("s", HeaderMap::new(), Bytes::new()),
    )
    .await;
    assert!(hung.is_err());
}

#[tokio::test]
async fn delayed_publish_signals_when_it_starts() {
    let client = AdvancedMockNatsClient::new();
    let entered = client.delay_next_publish_to("slow");
    let background = client.clone();
    let task = tokio::spawn(async move {
        background
            .publish_with_headers("slow", HeaderMap::new(), Bytes::new())
            .await
    });
    entered.await.unwrap();
    assert!(client.published_messages().is_empty(), "still pending");
    task.abort();
}
