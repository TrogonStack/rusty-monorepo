//! What is remembered between the steps of one login.

use std::collections::HashMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use reqwest::Url;
use rmcp::transport::auth::AuthorizationSession;
use sha2::{Digest, Sha256};

use super::client::{ClientId, LoopbackRedirect};
use crate::oauth::Confirmation;

/// Why an authorization request is refused, split by who may be told.
#[derive(Debug, thiserror::Error)]
pub(super) enum AuthorizationRequestError {
    /// No address in the request can be trusted, so only the browser is told.
    #[error("This client or its redirect address is not registered. Start again from your MCP client.")]
    Unregistered,
    /// The client is registered, so it is answered at its redirect (RFC 6749
    /// section 4.1.2.1).
    #[error("{reason}")]
    Refused {
        redirect: Box<LoopbackRedirect>,
        state: Option<String>,
        reason: RefusalReasonError,
    },
}

#[derive(Debug, Clone, Copy, thiserror::Error, PartialEq, Eq)]
pub(super) enum RefusalReasonError {
    #[error("no response type was named")]
    MissingResponseType,
    #[error("only the authorization code flow is supported")]
    ResponseType,
    #[error("a PKCE S256 code challenge is required")]
    Pkce,
    #[error("the request is for a different resource")]
    Resource,
}

impl RefusalReasonError {
    /// The OAuth `error` value (RFC 6749, RFC 8707).
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::MissingResponseType | Self::Pkce => "invalid_request",
            Self::ResponseType => "unsupported_response_type",
            Self::Resource => "invalid_target",
        }
    }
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
    ) -> Result<Self, AuthorizationRequestError> {
        let get = |name: &str| params.get(name).map(String::as_str);
        let (client_id, redirect) = get("client_id")
            .zip(get("redirect_uri"))
            .and_then(|(client_id, redirect)| Some((client_id, ClientId::registered(client_id, redirect)?)))
            .ok_or(AuthorizationRequestError::Unregistered)?;
        let state = get("state").map(str::to_owned);
        match Self::challenge(&get, resource) {
            Ok(challenge) => Ok(Self {
                server: server.to_owned(),
                client_id: client_id.to_owned(),
                redirect,
                state,
                challenge,
            }),
            Err(reason) => Err(AuthorizationRequestError::Refused {
                redirect: Box::new(redirect),
                state,
                reason,
            }),
        }
    }

    /// The rest of the request, once the client is known to be registered.
    fn challenge<'a>(
        get: &impl Fn(&str) -> Option<&'a str>,
        resource: &Url,
    ) -> Result<CodeChallenge, RefusalReasonError> {
        match get("response_type") {
            Some("code") => {}
            Some(_) => return Err(RefusalReasonError::ResponseType),
            None => return Err(RefusalReasonError::MissingResponseType),
        }
        let challenge = get("code_challenge")
            .filter(|_| get("code_challenge_method") == Some("S256"))
            .and_then(CodeChallenge::parse)
            .ok_or(RefusalReasonError::Pkce)?;
        if get("resource").is_some_and(|named| !names(named, resource)) {
            return Err(RefusalReasonError::Resource);
        }
        Ok(challenge)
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
