//! Publish, subscribe, and request round trips against a real server.
//!
//! These need a server: set `TROGON_NATS_TEST_URL`, put `nats-server` on `PATH`, or enable
//! `test-support-docker`. With none, they fail, unless `TROGON_NATS_TEST_SKIP=1` asks to skip.
#![cfg(feature = "test-support")]

use std::time::Duration;

use async_nats::{HeaderMap, Request};
use bytes::Bytes;
use futures_util::StreamExt;
use trogon_nats::client::{FlushClient, PublishClient, QueueSubscribeClient, RequestClient, SubscribeClient};
use trogon_nats::test_support::{confirm_subscribed, NatsTestServer};

const WAIT: Duration = Duration::from_secs(10);

macro_rules! server_or_skip {
    () => {
        match NatsTestServer::shared_or_skip() {
            Some(server) => server,
            None => return,
        }
    };
}

#[tokio::test]
async fn publish_reaches_a_subscriber_on_another_connection() {
    let server = server_or_skip!();
    let subscriber = server.client().await.expect("connect subscriber");
    let publisher = server.client().await.expect("connect publisher");

    let mut subscription = SubscribeClient::subscribe(&subscriber, "roundtrip.publish")
        .await
        .expect("subscribe");
    confirm_subscribed(&subscriber).await.expect("confirm subscription");

    let mut headers = HeaderMap::new();
    headers.insert("trace", "abc");
    PublishClient::publish_with_headers(&publisher, "roundtrip.publish", headers, Bytes::from_static(b"hello"))
        .await
        .expect("publish");
    FlushClient::flush(&publisher).await.expect("flush");

    let message = tokio::time::timeout(WAIT, subscription.next())
        .await
        .expect("a message within the deadline")
        .expect("subscription open");
    assert_eq!(message.payload, Bytes::from_static(b"hello"));
    assert_eq!(
        message
            .headers
            .expect("headers")
            .get("trace")
            .expect("trace header")
            .as_str(),
        "abc"
    );
}

#[tokio::test]
async fn request_gets_the_responders_reply() {
    let server = server_or_skip!();
    let responder = server.client().await.expect("connect responder");
    let requester = server.client().await.expect("connect requester");

    let mut requests = responder.subscribe("roundtrip.request").await.expect("subscribe");
    confirm_subscribed(&responder).await.expect("confirm subscription");
    let replier = responder.clone();
    let responder_task = tokio::spawn(async move {
        while let Some(request) = requests.next().await {
            if let Some(reply) = request.reply {
                replier
                    .publish(reply, Bytes::from_static(b"pong"))
                    .await
                    .expect("reply");
            }
        }
    });

    let reply = RequestClient::send_request(
        &requester,
        "roundtrip.request",
        Request::new()
            .headers(HeaderMap::new())
            .payload(Bytes::from_static(b"ping"))
            .timeout(Some(WAIT)),
    )
    .await
    .expect("reply");
    assert_eq!(reply.payload, Bytes::from_static(b"pong"));
    responder_task.abort();
}

#[tokio::test]
async fn queue_group_delivers_each_message_once() {
    let server = server_or_skip!();
    let first = server.client().await.expect("connect first");
    let second = server.client().await.expect("connect second");
    let publisher = server.client().await.expect("connect publisher");

    let mut a = QueueSubscribeClient::queue_subscribe(&first, "roundtrip.queue", "workers".to_owned())
        .await
        .expect("queue subscribe a");
    let mut b = QueueSubscribeClient::queue_subscribe(&second, "roundtrip.queue", "workers".to_owned())
        .await
        .expect("queue subscribe b");
    confirm_subscribed(&first).await.expect("confirm a");
    confirm_subscribed(&second).await.expect("confirm b");

    publisher
        .publish("roundtrip.queue", Bytes::from_static(b"job"))
        .await
        .expect("publish");
    publisher.flush().await.expect("flush");

    let got = tokio::select! {
        message = a.next() => message,
        message = b.next() => message,
    };
    assert_eq!(got.expect("one member receives it").payload, Bytes::from_static(b"job"));
    assert!(
        tokio::time::timeout(Duration::from_millis(300), async {
            tokio::select! { m = a.next() => m, m = b.next() => m }
        })
        .await
        .is_err(),
        "the other member must not receive a copy"
    );
}

#[tokio::test]
async fn dedicated_server_has_jetstream_and_is_stopped_on_drop() {
    if NatsTestServer::shared_or_skip().is_none() {
        return;
    }
    let server = NatsTestServer::start().expect("start a dedicated server");
    let client = server.client().await.expect("connect");
    let info = client
        .request("$JS.API.INFO", Bytes::new())
        .await
        .expect("JetStream API answers");
    let body = String::from_utf8_lossy(&info.payload);
    assert!(body.contains("account_info_response"), "unexpected reply: {body}");
    assert!(!body.contains("\"error\""), "JetStream is not enabled: {body}");
    let url = server.url().to_owned();
    let backend = server.backend_name();
    drop(server);
    if backend == "local" {
        let address = url.trim_start_matches("nats://").to_owned();
        let mut closed = false;
        for _ in 0..50 {
            if tokio::net::TcpStream::connect(&address).await.is_err() {
                closed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(closed, "the local server stops when its fixture is dropped");
    }
}
