//! OpenBao KV v2 backend, spoken over the HTTP API directly.
//!
//! # Why raw `reqwest` rather than a client crate
//!
//! The surface used here is five endpoints. A client crate would add a
//! dependency tree, its own error taxonomy to translate into
//! [`SecretsError`], and its own retry and renewal policies, all of which this
//! design deliberately does not want.
//!
//! # The status codes this maps, and how they were established
//!
//! Verified against OpenBao v2.6.0, because the inherited Vault documentation
//! does not state several of them:
//!
//! - A missing secret is `404` with an **empty** `errors` array.
//! - A missing *mount* is also `404`, but with a non-empty `errors` array. That
//!   is a configuration error, not a miss, so the two are distinguished by the
//!   body rather than the status.
//! - A rejected token is `403`, not `401`.
//! - `DELETE .../metadata/...` answers `204` whether or not the secret existed.
//! - `LIST` on an empty or absent folder is `404` with an empty `errors` array.
//!
//! # Why the token is re-read on every operation
//!
//! `trg mcp proxy` is a long-lived child process. Reading the token once at
//! construction would mean that a token expiring mid-session could only be
//! recovered by restarting the proxy, which in practice means restarting the
//! editor that spawned it. Re-reading makes `bao login` in any terminal enough.
//! The token is never persisted, cached, or renewed by `trg`.

use std::os::unix::fs::PermissionsExt as _;
mod constants;
mod transit;
mod transit_import;
pub use constants::DEFAULT_TIMEOUT_MS;
use constants::{DATA_ROUTE, DEFAULT_CONNECT_TIMEOUT_MS, HEALTH_ROUTE, MAX_REDIRECTS, METADATA_ROUTE};
use std::path::{Path, PathBuf};
use std::time::Duration;
pub use transit::{SignParameters, TransitPublicKey};
pub use transit_import::{wrap as wrap_for_transit, WrapError};

use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use tracing::Instrument;

use super::kv_v2::{Envelope, ErrorBody, ListPayload, ReadPayload};
use super::telemetry::{HttpSpan, ServerAddress, UrlTemplate};
use super::{BackendKind, SecretKey, SecretMap, SecretPath, SecretsError};
use crate::config::{FetchedSecrets, RawVarSource, VarResolveError};

/// How a config var addresses one value in this backend.
///
/// The path is relative to the backend's mount, prefix and owner, which is
/// why it is not the same type as [`super::KeychainReference`] despite being
/// spelled the same way: the two are joined onto entirely different things.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OpenbaoReference {
    path: SecretPath,
    key: SecretKey,
}

impl OpenbaoReference {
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

#[path = "openbao_types/__type_1_tokensource.rs"]
mod __type_1_tokensource;
pub use self::__type_1_tokensource::TokenSource;

#[path = "openbao_types/__type_2_tokenerror.rs"]
mod __type_2_tokenerror;
pub use self::__type_2_tokenerror::TokenError;

#[path = "openbao_types/__type_3_health.rs"]
mod __type_3_health;
pub use self::__type_3_health::Health;

/// What a `404` carrying no `errors` array means to the caller that asked.
///
/// A read that finds nothing found nothing. A write that finds nothing wrote
/// nothing, which is what something standing in front of OpenBao answers for a
/// path it does not know, so reporting it as a stored credential would lose the
/// credential silently.
#[derive(Clone, Copy)]
enum Absence {
    IsAMiss,
    IsAFailure,
}

#[path = "openbao_types/__type_4_openbaosettings.rs"]
mod __type_4_openbaosettings;
pub use self::__type_4_openbaosettings::OpenBaoSettings;

#[path = "openbao_types/__type_5_openbaobuilderror.rs"]
mod __type_5_openbaobuilderror;
pub use self::__type_5_openbaobuilderror::OpenBaoBuildError;

#[path = "openbao_types/__type_6_openbaobackend.rs"]
mod __type_6_openbaobackend;
pub use self::__type_6_openbaobackend::OpenBaoBackend;

fn is_path_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}

/// Whether one path segment addresses what it spells.
///
/// `.` and `..` are spelled with bytes [`is_path_byte`] allows, but the URL
/// parser resolves them before the request goes out, so a segment naming a
/// server would silently address a different secret.
fn is_addressable_segment(segment: &str) -> bool {
    !segment.is_empty() && segment != "." && segment != ".." && segment.bytes().all(is_path_byte)
}

/// The configured instance is the only origin allowed to receive the token,
/// and only a redirect that leaves the request intact is worth following.
///
/// reqwest strips only the headers it knows are sensitive, and `X-Vault-Token`
/// is not one of them, so a followed redirect re-sends the token verbatim. A
/// remote answering 307 with somewhere else is asking for the token, whether or
/// not the target is itself https.
fn only_this_origin(addr: &reqwest::Url) -> reqwest::redirect::Policy {
    let origin = addr.origin();
    reqwest::redirect::Policy::custom(move |attempt| {
        let status = attempt.status();
        if attempt.url().origin() != origin {
            attempt.stop()
        } else if !preserves_the_request(status) {
            attempt.error(format!(
                "answered {status} within its own origin, which would resend the request as a \
                 bodyless GET, so a write would store nothing"
            ))
        } else if attempt.previous().len() > MAX_REDIRECTS {
            attempt.error("too many redirects")
        } else {
            attempt.follow()
        }
    })
}

/// The error and everything under it, joined.
///
/// `SecretsError::Transport` carries prose rather than a source chain, and
/// reqwest puts the useful part underneath: a refused redirect displays as
/// "error following redirect for url (...)" and keeps the reason it was refused
/// one level down. Stopping at the top would report that something went wrong
/// without saying what.
fn with_causes(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut cause = e.source();
    while let Some(next) = cause {
        out.push_str(": ");
        out.push_str(&next.to_string());
        cause = next.source();
    }
    out
}

/// Whether following the redirect would leave the request as it was sent.
///
/// `301`, `302` and `303` are defined to become a bodyless `GET`, and reqwest
/// implements that. A `set` answered with one would come back as the read of an
/// untouched path, so the caller would be told a credential was stored when
/// nothing had been written. `307` and `308` keep the method and the body, and
/// are what OpenBao answers to send a standby to the active node, so refusing
/// the rewriting three costs nothing the cluster relies on.
fn preserves_the_request(status: reqwest::StatusCode) -> bool {
    matches!(
        status,
        reqwest::StatusCode::TEMPORARY_REDIRECT | reqwest::StatusCode::PERMANENT_REDIRECT
    )
}

/// The roots this backend trusts, which are the OS roots until a
/// `ca_cert_file` says otherwise.
///
/// A pinned deployment stays pinned: `tls_certs_only` replaces the OS roots
/// rather than merging with them, so a backend given a bundle trusts that
/// bundle and nothing else.
fn trusting_only(
    builder: reqwest::ClientBuilder,
    ca_cert_file: Option<&Path>,
) -> Result<reqwest::ClientBuilder, OpenBaoBuildError> {
    let Some(path) = ca_cert_file else {
        return Ok(builder);
    };
    let pem = std::fs::read(path).map_err(|cause| OpenBaoBuildError::CaCertRead {
        path: path.to_path_buf(),
        cause,
    })?;
    let certs = reqwest::Certificate::from_pem_bundle(&pem).map_err(|cause| OpenBaoBuildError::CaCertParse {
        path: path.to_path_buf(),
        cause,
    })?;
    // Anything without a PEM frame parses as a bundle of nothing rather than
    // as an error, so a `ca_cert_file` naming the wrong file would otherwise
    // build a client that trusts no root at all and fails only at the
    // handshake, far from the setting that caused it.
    if certs.is_empty() {
        return Err(OpenBaoBuildError::CaCertEmpty {
            path: path.to_path_buf(),
        });
    }
    Ok(builder.tls_certs_only(certs))
}

/// `list` with no prefix has no path to blame in an error, so the backend's
/// own prefix stands in for one.
fn prefix_anchor(prefix: &str) -> SecretPath {
    SecretPath::parse(if prefix.is_empty() { "." } else { prefix })
        .unwrap_or_else(|_| SecretPath::parse("openbao").expect("static path is valid"))
}

fn check_segment(field: &'static str, value: &str) -> Result<(), OpenBaoBuildError> {
    if is_addressable_segment(value) {
        Ok(())
    } else {
        Err(OpenBaoBuildError::Segment {
            field,
            value: value.to_string(),
        })
    }
}

/// Whether `X-Vault-Token` may be sent to this URL in the clear.
fn carries_a_token_safely(url: &reqwest::Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => match url.host_str() {
            Some("localhost") => true,
            Some(host) => host
                .trim_start_matches('[')
                .trim_end_matches(']')
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback()),
            None => false,
        },
        _ => false,
    }
}

fn join_or(errors: &[String], fallback: &str) -> String {
    if errors.is_empty() {
        fallback.to_string()
    } else {
        errors.join("; ")
    }
}

/// The values stay [`Value`] rather than deserializing straight into strings,
/// so a non-string is reported against the key that carries it instead of as a
/// serde error against the whole response.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "The existing backend error model stores a display cause with separately redacted payloads; retaining typed sources requires a coordinated error-model migration"
    )
)]
fn map_from_json(object: &Map<String, Value>, path: &SecretPath) -> Result<SecretMap, SecretsError> {
    // No `raw`: OpenBao credential storage arrived in #77, after #73 had
    // already moved credentials into a keyed map, so no path here has ever
    // held a pre-map blob for a caller to retry. Carrying the payload would
    // only put secret values somewhere they are not needed.
    let mut map = SecretMap::new();
    for (name, value) in object {
        let text = value.as_str().ok_or_else(|| SecretsError::Malformed {
            path: path.clone(),
            cause: format!("key `{name}` is not a string; `trg` stores only string values"),
            raw: None,
        })?;
        let key = SecretKey::parse(name).map_err(|e| SecretsError::Malformed {
            path: path.clone(),
            cause: e.to_string(),
            raw: None,
        })?;
        map.insert(key, SecretString::from(text.to_string()));
    }
    Ok(map)
}

/// Read a token file, refusing one any other user can read.
///
/// `bao login` writes `~/.vault-token` with mode 600. A file that has been
/// loosened is a live credential leak, and silently using it would hide that.
fn read_token_file(path: &Path) -> Result<SecretString, TokenError> {
    let unreadable = |source| TokenError::Unreadable {
        path: path.to_path_buf(),
        source,
    };

    let meta = std::fs::metadata(path).map_err(unreadable)?;

    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(TokenError::LooseMode {
            path: path.to_path_buf(),
            mode,
        });
    }

    let raw = std::fs::read_to_string(path).map_err(unreadable)?;

    let token = raw.trim();
    if token.is_empty() {
        return Err(TokenError::Empty {
            path: path.to_path_buf(),
        });
    }
    Ok(SecretString::from(token.to_string()))
}

/// Expand a leading `~` against `HOME`. Anything else is taken literally.
pub fn expand_tilde(raw: &str) -> PathBuf {
    expand_tilde_from(raw, std::env::var_os("HOME").map(PathBuf::from))
}

/// The half of [`expand_tilde`] that does not read the process environment, so
/// a test can pin a home directory without mutating it for every other thread.
fn expand_tilde_from(raw: &str, home: Option<PathBuf>) -> PathBuf {
    let Some(rest) = raw.strip_prefix('~') else {
        return PathBuf::from(raw);
    };
    let Some(home) = home else {
        return PathBuf::from(raw);
    };
    match rest.strip_prefix('/') {
        Some(tail) => home.join(tail),
        None if rest.is_empty() => home,
        // `~other/...` names another user's home, which is not expanded.
        None => PathBuf::from(raw),
    }
}

#[cfg(test)]
#[path = "openbao_tests.rs"]
mod tests;
