//! What the gateway checks before it will forward anything: that the request
//! came from this machine's own software, and that it holds the token.
//!
//! A browser tab can be made to send requests to `127.0.0.1`, and a hostile
//! page can point its own name at it (DNS rebinding). The `Host` and `Origin`
//! checks are what turn those away, as the MCP transport specification asks of
//! a local server. A token, when one is configured, turns away every other
//! local process that was not handed it, including other accounts on a shared
//! machine, since loopback is shared between them.

use axum::http::header::{AUTHORIZATION, HOST, ORIGIN};
use axum::http::uri::Authority;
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
#[derive(Clone)]
pub(super) struct LocalToken([u8; 32]);

impl LocalToken {
    pub(super) fn new(token: &SecretString) -> Self {
        Self(Sha256::digest(token.expose_secret().as_bytes()).into())
    }

    pub(super) fn accepts(&self, presented: &str) -> bool {
        let digest: [u8; 32] = Sha256::digest(presented.as_bytes()).into();
        digest
            .iter()
            .zip(self.0.iter())
            .fold(0u8, |difference, (a, b)| difference | (a ^ b))
            == 0
    }
}

/// The request's authority and `Origin`, which every relayed route checks.
///
/// HTTP/1.1 names the host in `Host`; HTTP/2 names it in `:authority`, which
/// arrives as the URI's authority and may come without a `Host` header. At
/// least one must be present, and every one present must be loopback.
pub(super) fn check_origin(uri: &Uri, headers: &HeaderMap) -> Result<(), Rejection> {
    // A `Host` that is not text cannot name a loopback address.
    let host = headers.get(HOST).map(|value| value.to_str().ok());
    let authority = uri.authority().map(|authority| Some(authority.as_str()));
    if host.is_none() && authority.is_none() {
        return Err(Rejection::Forbidden("missing Host header"));
    }
    if !host
        .into_iter()
        .chain(authority)
        .all(|named| named.is_some_and(is_local_authority))
    {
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

/// The name the request reached the gateway by, which [`check_origin`] has
/// already held to loopback.
pub(super) fn authority(uri: &Uri, headers: &HeaderMap) -> Option<Authority> {
    uri.authority()
        .cloned()
        .or_else(|| headers.get(HOST)?.to_str().ok()?.parse().ok())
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
        .parse::<Authority>()
        .is_ok_and(|authority| is_local_host(authority.host()))
}

pub(super) fn is_local_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
