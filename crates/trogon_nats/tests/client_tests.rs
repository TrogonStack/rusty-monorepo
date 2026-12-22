#![allow(clippy::unwrap_used)]

use async_nats::HeaderMap;
use bytes::Bytes;
use trogon_nats::client::{FlushClient, PublishClient, QueueSubscribeClient, RequestClient, SubscribeClient};

fn assert_clone_send_sync<T: Send + Sync + Clone + 'static>() {}

#[test]
fn async_nats_client_implements_every_operation_trait() {
    fn assert_all<C: PublishClient + RequestClient + SubscribeClient + QueueSubscribeClient + FlushClient>() {}
    assert_all::<async_nats::Client>();
    assert_clone_send_sync::<async_nats::Client>();
}

/// Code generic over one narrow trait compiles against the real client.
async fn publish_hello<C: PublishClient>(client: &C) -> Result<(), C::PublishError> {
    client
        .publish_with_headers("hello", HeaderMap::new(), Bytes::from_static(b"hi"))
        .await
}

#[allow(dead_code)]
async fn real_client_is_usable_where_the_trait_is_asked(client: async_nats::Client) {
    let _ = publish_hello(&client).await;
}
