//! macOS Keychain backend.
//!
//! One keychain generic-password item per [`SecretPath`]: the backend's
//! `service` is the item's service attribute and the path is its account
//! attribute. The item's payload is the JSON encoding of a [`SecretMap`], so a
//! path holding several keys still costs exactly one item.
//!
//! # Why we shell out to `/usr/bin/security` instead of using the `keyring` crate
//!
//! macOS's legacy file-based Keychain pins each item's ACL to the calling
//! process's **codesign identity** (its `cdhash`). `cargo build` produces a
//! fresh ad-hoc signature on every rebuild, so a binary built five minutes ago
//! looks like a *different* application to Keychain Services. The next read
//! pops a blocking GUI dialog ("X wants to use your `login` keychain"):
//! interactive use can click through, but `trg mcp proxy` is spawned by Cursor
//! as a headless child with no foreground window, so the prompt queues
//! invisibly and the child hangs (manifesting as MCP error -32000).
//!
//! The Apple C API that fixes this is `SecKeychainItemCreateFromContent` with
//! a `SecAccess` whose trusted-applications list is empty (= "any app may
//! access, no codesign check"). That's what `/usr/bin/security
//! add-generic-password -A` does internally, and it's the posture every other
//! macOS dev-tool CLI takes for the same reason (`1password-cli`, `gh`, etc.).
//!
//! The Rust `keyring` crate does **not** expose this knob, and its maintainer
//! has explicitly declared it out of scope for the legacy file-based Keychain.
//! The canonical upstream issues:
//!
//! - <https://github.com/open-source-cooperative/keyring-rs/issues/272>:
//!   "Tauri with keyring - asking for permission?" Same root cause; maintainer
//!   confirms the ACL settings "aren't available via `keyring`" and recommends
//!   switching to the data-protection keychain (see next paragraph).
//! - <https://github.com/open-source-cooperative/keyring-rs/issues/23>:
//!   "macOS requests password twice for each `get_password`". Earliest report
//!   of the same symptom; closed with "instruct users to Always Allow".
//!
//! Their recommended workaround, switching to the data-protection (modern)
//! Keychain via `apple-native-keyring-store`'s `protected` feature, requires
//! a provisioning profile and is documented as unusable for command-line
//! tools in that crate's own module docs:
//! <https://docs.rs/apple-native-keyring-store/1.0.0/apple_native_keyring_store/protected/index.html>
//! (verbatim: *"Since command-line tools cannot be code-signed, there's not
//! much point in their using this module."*).
//!
//! `security-framework` likewise wraps only `SecKeychainAddGenericPassword`,
//! which doesn't take a `SecAccess` parameter, see
//! `os::macos::passwords.rs::add_generic_password` (passes `ptr::null_mut()`).
//! Recent access-control work in that crate targets the data-protection
//! keychain path only, not the legacy ACL we need:
//!
//! - <https://github.com/kornelski/rust-security-framework/pull/178>:
//!   "Support access control options" (data-protection keychain).
//! - <https://github.com/kornelski/rust-security-framework/pull/220>:
//!   "Support user-defined generic password options/attributes"
//!   (data-protection keychain).
//!
//! # What this means in practice
//!
//! - `add-generic-password -U -A`: creates the item with an empty
//!   trusted-applications ACL, so subsequent reads never trigger a prompt
//!   regardless of which binary cdhash made the call.
//! - The secret is passed with `-w` on the child process argv (macOS `security`
//!   does not accept this payload from stdin for `add-generic-password`). The
//!   process is short-lived; avoiding argv would require a native Keychain API
//!   path that still reproduces the `-A` ACL semantics above.
//! - `find-generic-password -w`: returns the secret to stdout; we parse the
//!   "could not be found" stderr token to distinguish "no such item" from a
//!   genuine error.
//! - `delete-generic-password`: idempotent on missing items via the same
//!   stderr check.
//!
//! Cost is one process spawn per call (~3-5 ms on Apple Silicon). For the
//! `trg mcp proxy` workload (one load at startup, one save per token refresh)
//! this is unmeasurable. The benefit is that we avoid pulling in the
//! `keyring` / `keyring-core` / `apple-native-keyring-store` /
//! `security-framework` / `core-foundation` dependency chain while remaining
//! exactly as auditable.

mod constants;
pub use constants::DEFAULT_SERVICE;
use constants::SECURITY_BIN;
use std::path::PathBuf;
use std::process::Stdio;

use secrecy::SecretString;
use tokio::process::Command;
use tracing::Instrument;

use super::telemetry::CliSpan;
use super::{BackendKind, SecretKey, SecretMap, SecretPath, SecretsError};
use crate::telemetry::propagation;

/// How a config var addresses one value in this backend.
///
/// A path names the keychain item, whose account attribute it becomes, and a
/// key names one field of the [`SecretMap`] that item's payload encodes.
///
/// A distinct type from [`super::OpenbaoReference`] even though both are
/// path-and-key shaped: the path lands on a service and account pair here and
/// on a mount, prefix and owner there, so they are the same spelling of two
/// different things.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeychainReference {
    path: SecretPath,
    key: SecretKey,
}

impl KeychainReference {
    pub fn new(path: SecretPath, key: SecretKey) -> Self {
        Self { path, key }
    }

    pub fn path(&self) -> &SecretPath {
        &self.path
    }

    pub fn key(&self) -> &SecretKey {
        &self.key
    }
}

#[path = "keychain_types/__type_1_keychainbackend.rs"]
mod __type_1_keychainbackend;
pub use self::__type_1_keychainbackend::KeychainBackend;

fn classify(stderr: &str, op: &str) -> SecretsError {
    let stderr = stderr.trim();
    if stderr.contains("User interaction is not allowed") || stderr.contains("-25308") {
        return SecretsError::PermissionDenied(format!("keychain refused `{op}` without user interaction: {stderr}"));
    }
    SecretsError::Transport(format!("security {op} failed: {stderr}"))
}

#[cfg(all(test, target_os = "macos"))]
#[path = "keychain_tests.rs"]
mod tests;
