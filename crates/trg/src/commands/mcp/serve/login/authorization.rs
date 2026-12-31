//! What is remembered between the steps of one login.

use std::collections::HashMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use reqwest::Url;
use rmcp::transport::auth::AuthorizationSession;
use sha2::{Digest, Sha256};

use super::client::{ClientId, LoopbackRedirect};
use crate::oauth::Confirmation;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(super) enum InvalidRequestError {
    #[error("This client or its redirect address is not registered. Start again from your MCP client.")]
    Unregistered,
    #[error("Only the authorization code flow is supported.")]
    ResponseType,
    #[error("A PKCE S256 code challenge is required.")]
    Pkce,
    #[error("The request is for a different resource.")]
    Resource,
}

/// A host's authorization request, once it has been found sound.
pub(super) struct HostRequest {
    pub(super) server: String,
    pub(super) client_id: String,
    pub(super) redirect: LoopbackRedirect,
    pub(super) state: Option<String>,
    pub(super) challenge: CodeChallenge,
}

impl HostRequest {
    pub(super) fn parse(
        params: &HashMap<String, String>,
        server: &str,
        resource: &Url,
    ) -> Result<Self, InvalidRequestError> {
        let get = |name: &str| params.get(name).map(String::as_str);
        let client_id = get("client_id").ok_or(InvalidRequestError::Unregistered)?;
        let redirect = get("redirect_uri")
            .and_then(|redirect| ClientId::registered(client_id, redirect))
            .ok_or(InvalidRequestError::Unregistered)?;
        if get("response_type") != Some("code") {
            return Err(InvalidRequestError::ResponseType);
        }
        let challenge = get("code_challenge")
            .filter(|_| get("code_challenge_method") == Some("S256"))
            .and_then(CodeChallenge::parse)
            .ok_or(InvalidRequestError::Pkce)?;
        if get("resource").is_some_and(|named| !names(named, resource)) {
            return Err(InvalidRequestError::Resource);
        }
        Ok(Self {
            server: server.to_owned(),
            client_id: client_id.to_owned(),
            redirect,
            state: get("state").map(str::to_owned),
            challenge,
        })
    }

    pub(super) fn error(&self, issuer: &Url, error: &str) -> Url {
        self.redirect.answer(issuer, self.state.as_deref(), ("error", error))
    }
}

/// Whether an RFC 8707 `resource` value names `resource`.
pub(super) fn names(value: &str, resource: &Url) -> bool {
    Url::parse(value).is_ok_and(|value| value.as_str().trim_end_matches('/') == resource.as_str())
}

/// An S256 code challenge: the digest of a verifier the host holds.
pub(super) struct CodeChallenge(String);

impl CodeChallenge {
    fn parse(value: &str) -> Option<Self> {
        URL_SAFE_NO_PAD
            .decode(value)
            .is_ok_and(|digest| digest.len() == 32)
            .then(|| Self(value.to_owned()))
    }

    pub(super) fn is_met_by(&self, verifier: &str) -> bool {
        (43..=128).contains(&verifier.len()) && URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())) == self.0
    }
}

/// A login the upstream provider has not answered yet.
pub(super) struct UpstreamLogin {
    pub(super) asked: HostRequest,
    pub(super) session: AuthorizationSession,
    pub(super) confirmation: Box<Confirmation>,
}
