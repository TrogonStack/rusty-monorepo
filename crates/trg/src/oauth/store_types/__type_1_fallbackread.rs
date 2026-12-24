#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where the most recent `load` actually found credentials, when that was
/// not `path`.
///
/// Modelled on [`StorageFailure`] for the same reason: the store is moved
/// into rmcp and never seen again, so this is the only way a caller learns a
/// load fell through to the pre-`machine_id` shared path rather than the
/// machine-scoped one it asked for.
#[derive(Clone, Default)]
pub struct FallbackRead(pub(super) Arc<Mutex<Option<SecretPath>>>);

impl FallbackRead {
    pub(super) fn record(&self, path: Option<SecretPath>) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = path;
        }
    }

    /// The shared path the most recent `load` actually read from, if it fell
    /// back to one.
    pub fn get(&self) -> Option<SecretPath> {
        self.0.lock().ok().and_then(|slot| slot.clone())
    }
}
