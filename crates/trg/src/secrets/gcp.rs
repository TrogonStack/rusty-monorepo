//! Google Cloud Secret Manager backend, driven through an authenticated
//! `gcloud` CLI.
//!
//! # Why we shell out to `gcloud` instead of calling the API
//!
//! A native client would need an OAuth stack for Application Default
//! Credentials, a gRPC or REST client for Secret Manager, and a decision about
//! which credential source wins when several exist. `gcloud` already is all of
//! that, and the session it holds is the one a developer's shell, and a CI job
//! that ran `google-github-actions/auth`, already trust. Shelling out reuses it
//! with nothing new to authenticate or store, which is the same trade
//! [`super::onepassword`] makes for `op` and [`super::keychain`] makes for
//! `security`, and it adds no dependency to this crate.
//!
//! # Why the project is required and never inferred
//!
//! `gcloud` resolves a missing `--project` from `core/project`, which is
//! machine-local state the config does not say. The same
//! `[secrets.backends.<name>]` would then read one project on a laptop and
//! another in CI, and a write could land somewhere nobody meant. [`GcpProject`]
//! is therefore mandatory and every invocation carries `--project`.
//!
//! The account is mandatory for the same reason: `gcloud`'s active account is
//! machine-local state too, so every invocation carries `--account` and a
//! machine signed into several identities always acts as the one the config
//! names.
//!
//! `--account` alone does not hold that. `gcloud` prefers an access token, an
//! access token file or a credential file override over the account it was
//! told to use, and impersonation replaces the result with another principal.
//! Every invocation therefore blanks those settings, so the identity is the
//! stored credential of the configured account or `gcloud` refuses.
//!
//! The credential file is the one exception, because it is how a CI job that ran
//! `google-github-actions/auth` hands over its identity, and that identity is
//! not in `gcloud auth list`. It is kept only after `trg` reads the file and
//! finds the principal `gcloud` would act as (`client_email` of a service
//! account key, the impersonated service account of an `external_account` file)
//! equal to the configured account. A file that names no such principal, or a
//! different one, fails the call with a message instead of acting as someone
//! else or silently ignoring the file.
//!
//! # Why `gcloud` is kept from logging
//!
//! `gcloud` can log HTTP requests and responses to its log files
//! (`core/log_http`), and a `versions access` response holds the secret as
//! `payload.data`. Documenting that the setting must stay off would leave the
//! secret one `gcloud config set` away from sitting on disk for the 30 days
//! `gcloud` keeps its logs. Every invocation therefore passes `--no-log-http`,
//! which outranks the environment and the properties file, and disables file
//! logging outright.
//!
//! # Addressing
//!
//! A value is addressed by its [`GcpSecretId`] alone. A Secret Manager secret is
//! one opaque payload, and the payloads are versions rather than fields, so
//! there is no `key` for a reference to carry. Reads take the `latest` version.
//!
//! # What this writes, and what it does not
//!
//! The one write is `gcloud secrets versions add`, with the value on stdin so it
//! never reaches argv. It never creates a secret. The container (its
//! replication policy, IAM, labels, rotation) is infrastructure that something
//! like Terraform owns, and a tool that quietly created one would also decide
//! those settings. A container that is missing is reported as such rather than
//! made.
//!
//! # Why reads go through `--format=get(payload.data)`
//!
//! Plain `versions access` formats the payload as UTF-8 text, and `gcloud`'s own
//! help warns that this can corrupt binary secrets. Asking for the base64 form
//! and decoding it here returns the stored bytes exactly, including a trailing
//! newline, which a PEM private key ends with and a client may require.

mod constants;
mod credential_file;
use constants::{
    DISABLE_FILE_LOGGING, ERRORS_ONLY, GCLOUD_TIMEOUT, IDENTITY_OVERRIDES, LATEST, NO_LOG_HTTP, QUIET,
    SECRET_ID_MAX_LEN, USER_OUTPUT,
};
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use base64::{alphabet, Engine};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tracing::Instrument;

pub use constants::CREDENTIAL_FILE_OVERRIDE;
pub use credential_file::{CredentialFileError, VerifiedCredentialFile};

use super::telemetry::{CliSpan, TIMEOUT};
use super::{BackendKind, SecretPath, SecretsError};
use crate::telemetry::propagation;

/// The `gcloud` subcommands this backend drives, as a closed set so the one
/// that lands on a span is always a fixed phrase and never an argument.
#[derive(Debug, Clone, Copy)]
enum GcloudCommand {
    VersionsAccess,
    VersionsAdd,
    SecretsDescribe,
    SecretsList,
    AuthList,
}

impl GcloudCommand {
    fn as_str(self) -> &'static str {
        match self {
            Self::VersionsAccess => "secrets versions access",
            Self::VersionsAdd => "secrets versions add",
            Self::SecretsDescribe => "secrets describe",
            Self::SecretsList => "secrets list",
            Self::AuthList => "auth list",
        }
    }

    fn words(self) -> &'static [&'static str] {
        match self {
            Self::VersionsAccess => &["secrets", "versions", "access"],
            Self::VersionsAdd => &["secrets", "versions", "add"],
            Self::SecretsDescribe => &["secrets", "describe"],
            Self::SecretsList => &["secrets", "list"],
            Self::AuthList => &["auth", "list"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GcpProjectError {
    #[error("Google Cloud project id must not be empty")]
    Empty,

    #[error(
        "Google Cloud project id `{0}` must be 6 to 30 characters of lowercase letters, digits and `-`, starting with a letter and not ending with `-`; a project number or display name is not an id"
    )]
    Shape(String),
}

#[path = "gcp_types/__type_1_gcpproject.rs"]
mod __type_1_gcpproject;
pub use self::__type_1_gcpproject::GcpProject;

#[path = "gcp_types/__type_2_gcpaccounterror.rs"]
mod __type_2_gcpaccounterror;
pub use self::__type_2_gcpaccounterror::GcpAccountError;

#[path = "gcp_types/__type_3_gcpaccount.rs"]
mod __type_3_gcpaccount;
pub use self::__type_3_gcpaccount::GcpAccount;

#[path = "gcp_types/__type_4_gcpsecretiderror.rs"]
mod __type_4_gcpsecretiderror;
pub use self::__type_4_gcpsecretiderror::GcpSecretIdError;

#[path = "gcp_types/__type_5_gcpsecretid.rs"]
mod __type_5_gcpsecretid;
pub use self::__type_5_gcpsecretid::GcpSecretId;

#[path = "gcp_types/__type_6_gcpversion.rs"]
mod __type_6_gcpversion;
pub use self::__type_6_gcpversion::GcpVersion;

#[path = "gcp_types/__type_7_gcpreference.rs"]
mod __type_7_gcpreference;
pub use self::__type_7_gcpreference::GcpReference;

#[path = "gcp_types/__type_8_gcloudaccount.rs"]
mod __type_8_gcloudaccount;
pub use self::__type_8_gcloudaccount::GcloudAccount;

/// What a failed `gcloud` call said it was, read from the text it printed.
///
/// `gcloud` exits 1 for everything and names the cause only in stderr, so the
/// tokens here are the ones its Secret Manager errors carry: the gRPC status
/// name on the API errors, which has been stable across releases.
#[derive(Debug, PartialEq, Eq)]
enum Failure {
    NotFound,
    Denied,
    Other,
}

fn classify(stderr: &str) -> Failure {
    if stderr.contains("PERMISSION_DENIED") || stderr.contains("does not have permission") {
        Failure::Denied
    } else if stderr.contains("NOT_FOUND") || stderr.contains("not found") || stderr.contains("was not found") {
        Failure::NotFound
    } else {
        Failure::Other
    }
}

/// Whether a failed `versions access` said the version exists but is disabled
/// or destroyed, which is `FAILED_PRECONDITION: ... is in DISABLED state`.
///
/// Only those two states. Any other `FAILED_PRECONDITION` is not a statement
/// about the version and stays an error. A destroyed version cannot come back,
/// so adding one is the only way forward, and that is the same path as a
/// disabled one.
fn is_unreadable_state(stderr: &str) -> bool {
    stderr.contains("FAILED_PRECONDITION")
        && (stderr.contains("is in DISABLED state") || stderr.contains("is in DESTROYED state"))
}

#[path = "gcp_types/__type_9_gcpbackend.rs"]
mod __type_9_gcpbackend;
pub use self::__type_9_gcpbackend::GcpBackend;

/// Which half of one invocation failed, so each keeps its own message.
enum Exchange {
    Send(std::io::Error),
    Wait(std::io::Error),
}

/// `gcloud` prints `payload.data` as URL-safe base64, and which of the padded
/// and unpadded forms it uses is not something to depend on.
fn payload_engine() -> GeneralPurpose {
    GeneralPurpose::new(
        &alphabet::URL_SAFE,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    )
}

#[cfg(test)]
#[path = "gcp_tests.rs"]
mod tests;
