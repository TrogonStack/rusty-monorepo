//! A host's registration, which travels in its `client_id`.
//!
//! Anybody who can reach the gateway may register, so a registration vouches
//! for nothing beyond the addresses it names, and those are checked again each
//! time it is read back. Keeping it in the id leaves nothing to bound or to
//! lose on a restart.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use reqwest::Url;

use super::super::constants::{MAX_REDIRECT_URI, MAX_REDIRECT_URIS};
use super::super::guard::is_local_host;

/// An `http` address on this machine, kept exactly as the host wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LoopbackRedirect {
    written: String,
    url: Url,
}

impl LoopbackRedirect {
    pub(super) fn parse(written: &str) -> Option<Self> {
        // The URL parser drops tabs and newlines rather than refusing them.
        if written.len() > MAX_REDIRECT_URI || !written.bytes().all(|byte| byte.is_ascii_graphic()) {
            return None;
        }
        let url = Url::parse(written).ok()?;
        let plain = url.scheme() == "http"
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.host_str().is_some_and(is_local_host);
        plain.then(|| Self {
            written: written.to_owned(),
            url,
        })
    }

    pub(super) fn as_str(&self) -> &str {
        &self.written
    }

    /// `host:port`, to show the user where the answer will go.
    pub(super) fn authority(&self) -> String {
        self.url.authority().to_owned()
    }

    /// The redirect carrying an authorization response (RFC 6749 section
    /// 4.1.2, RFC 9207).
    pub(super) fn answer(&self, issuer: &Url, state: Option<&str>, result: (&str, &str)) -> Url {
        let mut url = self.url.clone();
        {
            let mut query = url.query_pairs_mut();
            query.append_pair(result.0, result.1);
            if let Some(state) = state {
                query.append_pair("state", state);
            }
            query.append_pair("iss", issuer.as_str());
        }
        url
    }
}

#[derive(Debug, thiserror::Error)]
#[error("a client registers between one and {MAX_REDIRECT_URIS} redirect URIs")]
pub(super) struct RedirectCountError;

#[derive(Debug)]
pub(super) struct ClientId(String);

impl ClientId {
    pub(super) fn register(
        redirects: Vec<LoopbackRedirect>,
    ) -> Result<(Self, Vec<LoopbackRedirect>), RedirectCountError> {
        if redirects.is_empty() || redirects.len() > MAX_REDIRECT_URIS {
            return Err(RedirectCountError);
        }
        let written: Vec<_> = redirects.iter().map(LoopbackRedirect::as_str).collect();
        let id = URL_SAFE_NO_PAD.encode(serde_json::Value::from(written).to_string());
        Ok((Self(id), redirects))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    /// The registered address that is exactly `redirect`, if `client_id` is a
    /// registration that names it.
    pub(super) fn registered(client_id: &str, redirect: &str) -> Option<LoopbackRedirect> {
        let decoded = URL_SAFE_NO_PAD.decode(client_id).ok()?;
        let written: Vec<String> = serde_json::from_slice(&decoded).ok()?;
        written
            .iter()
            .find(|candidate| candidate.as_str() == redirect)
            .and_then(|candidate| LoopbackRedirect::parse(candidate))
    }
}
