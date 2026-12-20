//! What the gateway checks before it will forward anything: that the request
//! came from this machine's own software, and that it holds the token.
//!
//! A browser tab can be made to send requests to `127.0.0.1`, and a hostile
//! page can point its own name at it (DNS rebinding). The `Host` and `Origin`
//! checks are what turn those away, as the MCP transport specification asks of
//! a local server. The token is what turns away every other local process that
//! was not handed it.

use axum::http::header::{AUTHORIZATION, HOST, ORIGIN};
use axum::http::{HeaderMap, Uri};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use std::net::IpAddr;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Rejection {
    /// The request names a host or an origin that is not this machine.
    Forbidden(&'static str),
    /// The bearer token is absent or wrong.
    Unauthorized,
}

/// The token the gateway asks for, kept as a digest so that comparing it takes
/// the same time whatever was presented and wherever it first differs.
pub(super) struct LocalToken([u8; 32]);

impl LocalToken {
    pub(super) fn new(token: &SecretString) -> Self {
        Self(Sha256::digest(token.expose_secret().as_bytes()).into())
    }

    fn accepts(&self, presented: &str) -> bool {
        let digest: [u8; 32] = Sha256::digest(presented.as_bytes()).into();
        digest
            .iter()
            .zip(self.0.iter())
            .fold(0u8, |difference, (a, b)| difference | (a ^ b))
            == 0
    }
}

/// `Host` and `Origin`, which every route checks, the health one included.
pub(super) fn check_origin(headers: &HeaderMap) -> Result<(), Rejection> {
    let host = headers
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .ok_or(Rejection::Forbidden("missing Host header"))?;
    if !is_local_authority(host) {
        return Err(Rejection::Forbidden("Host is not a loopback address"));
    }
    if let Some(origin) = headers.get(ORIGIN) {
        let local = origin
            .to_str()
            .ok()
            .and_then(|origin| origin.parse::<Uri>().ok())
            .and_then(|uri| uri.authority().map(|authority| is_local_host(authority.host())))
            .unwrap_or(false);
        if !local {
            return Err(Rejection::Forbidden("Origin is not a loopback address"));
        }
    }
    Ok(())
}

pub(super) fn check_bearer(headers: &HeaderMap, token: &LocalToken) -> Result<(), Rejection> {
    let presented = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(bearer_token);
    match presented {
        Some(presented) if token.accepts(presented) => Ok(()),
        _ => Err(Rejection::Unauthorized),
    }
}

fn bearer_token(value: &str) -> Option<&str> {
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

fn is_local_authority(authority: &str) -> bool {
    authority
        .parse::<axum::http::uri::Authority>()
        .is_ok_and(|authority| is_local_host(authority.host()))
}

fn is_local_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
