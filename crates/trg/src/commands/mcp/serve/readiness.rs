use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Whether the gateway should be sent requests.
///
/// Held in the process and read on every probe, so a probe never calls an
/// upstream: a server that is down must not take the gateway out of rotation
/// for the servers that are up.
#[derive(Clone, Debug)]
pub(super) struct Readiness(Arc<AtomicBool>);

impl Readiness {
    pub(super) fn new() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }

    pub(super) fn is_ready(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Called as shutdown begins, before open requests drain.
    pub(super) fn begin_shutdown(&self) {
        self.0.store(false, Ordering::Release);
    }
}
