use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use tokio::sync::Notify;

/// Whether the gateway should be sent requests, and how many relayed
/// requests are still open.
///
/// Held in the process and read on every probe, so a probe never calls an
/// upstream: a server that is down must not take the gateway out of rotation
/// for the servers that are up.
#[derive(Clone, Debug)]
pub(super) struct Readiness(Arc<State>);

#[derive(Debug)]
struct State {
    ready: AtomicBool,
    open: AtomicUsize,
    idle: Notify,
}

impl Readiness {
    pub(super) fn new() -> Self {
        Self(Arc::new(State {
            ready: AtomicBool::new(true),
            open: AtomicUsize::new(0),
            idle: Notify::new(),
        }))
    }

    pub(super) fn is_ready(&self) -> bool {
        self.0.ready.load(Ordering::Acquire)
    }

    /// Called as shutdown begins, before open requests drain.
    pub(super) fn begin_shutdown(&self) {
        self.0.ready.store(false, Ordering::Release);
    }

    /// Counts a relayed request as open until the returned guard drops, or
    /// refuses it once shutdown has begun. Counting before checking means a
    /// request admitted as shutdown begins is still waited for.
    pub(super) fn admit(&self) -> Option<Open> {
        self.0.open.fetch_add(1, Ordering::AcqRel);
        let open = Open(Arc::clone(&self.0));
        self.is_ready().then_some(open)
    }

    /// Resolves once no relayed request is open.
    pub(super) async fn drained(&self) {
        loop {
            let idle = self.0.idle.notified();
            tokio::pin!(idle);
            idle.as_mut().enable();
            if self.0.open.load(Ordering::Acquire) == 0 {
                return;
            }
            idle.await;
        }
    }
}

/// One open relayed request, carried by its response body so a stream counts
/// until its last byte is sent.
#[derive(Debug)]
pub(super) struct Open(Arc<State>);

impl Drop for Open {
    fn drop(&mut self) {
        if self.0.open.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}
