use async_nats::Message;
use futures_core::Stream;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::sync::mpsc;

/// The subscription a mock hands out. It ends when its [`MessageSender`](super::MessageSender) is dropped.
#[derive(Debug)]
pub struct MockSubscription {
    pub(super) receiver: mpsc::UnboundedReceiver<Message>,
}

impl Stream for MockSubscription {
    type Item = Message;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Message>> {
        self.receiver.poll_recv(cx)
    }
}
