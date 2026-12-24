//! Adapter from rmcp's `CredentialStore` onto a [`Backend`].
//!
//! rmcp owns the `StoredCredentials` shape and takes ownership of the store, so
//! this is the one place left that needs `#[async_trait]`: the trait is rmcp's,
//! and it must stay dyn-compatible for them. Everything below it dispatches
//! statically.
//!
//! A whole `StoredCredentials` serializes into one key ([`CREDENTIALS_KEY`])
//! of the map stored at the server's [`SecretPath`], which keeps the backend
//! ignorant of OAuth and leaves room for other keys at the same path later.

mod constants;
pub use constants::CREDENTIALS_KEY;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rmcp::transport::auth::{AuthError, CredentialStore, StoredCredentials};
use secrecy::{ExposeSecret, SecretString};

use crate::oauth::telemetry::CredentialAccess;
use crate::secrets::{Backend, SecretKey, SecretMap, SecretPath, SecretsError};
use crate::shell::quote_for_shell;

/// Everything `load`'s read can conclude once it has already tried
/// [`CREDENTIALS_KEY`].
///
/// Kept apart from [`SecretsError`], which the backend layer owns and which
/// therefore stays ignorant of what an OAuth credential looks like.
#[derive(Debug, thiserror::Error)]
enum CredentialReadError {
    /// The stored payload failed to parse. A `serde_json` decode error
    /// would say this too, but with a line and column a person cannot act
    /// on; this names the actual situation and its fix instead.
    #[error(
        "no OAuth credentials could be read at `{path}`: the stored payload does not match any \
         shape this trg understands"
    )]
    Corrupt { path: SecretPath },
}

/// Where the store leaves what it was actually told, on the way past rmcp.
///
/// [`CredentialStore`] may only answer with rmcp's [`AuthError`], whose one
/// variant able to carry a storage failure renders as `Internal error: ...`.
/// That reads like a bug in `trg` rather than the expired token it usually is,
/// so the message written here is what the caller reports instead.
///
/// Cloning shares the slot, which is the point: the store itself is moved into
/// rmcp and never seen again.
#[derive(Clone, Default)]
pub struct StorageFailure(Arc<Mutex<Option<String>>>);

impl StorageFailure {
    fn record(&self, message: &str) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(message.to_string());
        }
    }

    /// The last failure, if the store reached the backend and was refused.
    pub fn take(&self) -> Option<String> {
        self.0.lock().ok().and_then(|mut slot| slot.take())
    }
}

#[path = "store_types/__type_1_fallbackread.rs"]
mod __type_1_fallbackread;
pub use self::__type_1_fallbackread::FallbackRead;

#[path = "store_types/__type_2_oauthcredentialstore.rs"]
mod __type_2_oauthcredentialstore;
pub use self::__type_2_oauthcredentialstore::OAuthCredentialStore;

/// How a read treats a failure to read the shared fallback path.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FallbackReads {
    /// A courtesy: the failure is logged and the slot is taken as empty, so
    /// that a login or a proxy is not blocked by a path it does not depend on.
    Lenient,
    /// The failure is the answer, for a caller that reports what is stored and
    /// must not call an unreadable slot empty.
    Strict,
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
