use std::net::IpAddr;

use http::header::AUTHORIZATION;
use http::{HeaderMap, HeaderName};
use secrecy::SecretString;

use crate::constants::MAX_TOKEN_BYTES;
use crate::{AuthConfig, BrowserAuth, DirectOidcConfig, JwtConfig, TokenHeader, TrustedProxyConfig};

/// The one credential that decides who a request acts for.
///
/// It is selected, not verified. Verify a token against the settings it comes
/// with before trusting anything in it.
#[derive(Clone, Debug)]
pub enum RequestCredential<'a> {
    /// An API client sent its own token.
    Bearer {
        /// The unverified token.
        token: SecretString,
        /// The settings the token must satisfy.
        config: &'a JwtConfig,
    },
    /// The trusted proxy forwarded the token of the person it signed in.
    TrustedProxy {
        /// The unverified token.
        token: SecretString,
        /// The settings the token must satisfy.
        config: &'a TrustedProxyConfig,
    },
    /// The application's own browser session decides, if the request has one.
    BrowserSession(&'a DirectOidcConfig),
}

/// The reason a request has no usable credential. Answer each with 401.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RequestCredentialError {
    /// The request carries no token and the application owns no browser session.
    #[error("the request carries no credential")]
    Missing,
    /// The token header is repeated or does not hold one well-formed token.
    #[error("the request's token header is malformed")]
    Malformed,
    /// A proxy token arrived from outside the trusted proxy networks.
    #[error("the request's proxy token did not come from a trusted proxy")]
    UntrustedPeer,
}

impl AuthConfig {
    /// Select the credential a request must be authenticated with.
    ///
    /// When API bearer tokens are configured, an `Authorization` header always
    /// decides, even a malformed one. The request never falls back to a proxy
    /// token or browser session, so a caller that names itself is never answered
    /// as somebody else. Without bearer tokens or a proxy that forwards its token
    /// there, `Authorization` is ignored.
    ///
    /// `peer` is the address of the direct connection, never one read from a
    /// header. Without it, no proxy token is trusted.
    pub fn request_credential(
        &self,
        headers: &HeaderMap,
        peer: Option<IpAddr>,
    ) -> Result<RequestCredential<'_>, RequestCredentialError> {
        if let Some(config) = self.bearer() {
            if let Some(token) = bearer_token(headers)? {
                return Ok(RequestCredential::Bearer { token, config });
            }
        }
        match self.browser() {
            Some(BrowserAuth::DirectOidc(config)) => Ok(RequestCredential::BrowserSession(config)),
            Some(BrowserAuth::TrustedProxy(config)) => {
                let token = token_in(headers, config.token_header)?;
                if !peer.is_some_and(|peer| config.trusted_proxy_networks.contains(peer)) {
                    return Err(RequestCredentialError::UntrustedPeer);
                }
                Ok(RequestCredential::TrustedProxy { token, config })
            }
            None => Err(RequestCredentialError::Missing),
        }
    }
}

/// Read the bearer token an API client sent, unverified.
///
/// `None` means there is no `Authorization` header, the only case in which
/// another sign-in method may decide. Use this directly when a service behind the
/// application verifies the token, for example an opaque API key. Otherwise use
/// [`AuthConfig::request_credential`].
pub fn bearer_token(headers: &HeaderMap) -> Result<Option<SecretString>, RequestCredentialError> {
    match token_in(headers, TokenHeader::Authorization) {
        Ok(token) => Ok(Some(token)),
        Err(RequestCredentialError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "A header that is not text is refused like any other malformed one, and the source says nothing more."
    )
)]
fn token_in(headers: &HeaderMap, header: TokenHeader) -> Result<SecretString, RequestCredentialError> {
    let name = match header {
        TokenHeader::Authorization => AUTHORIZATION,
        TokenHeader::XForwardedAccessToken => HeaderName::from_static("x-forwarded-access-token"),
    };
    let mut values = headers.get_all(name).iter();
    let value = values.next().ok_or(RequestCredentialError::Missing)?;
    if values.next().is_some() {
        return Err(RequestCredentialError::Malformed);
    }
    let value = value.to_str().map_err(|_| RequestCredentialError::Malformed)?;
    let token = match header {
        TokenHeader::Authorization => value
            .split_once(' ')
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("Bearer"))
            .map(|(_, token)| token.trim_start_matches(' '))
            .ok_or(RequestCredentialError::Malformed)?,
        TokenHeader::XForwardedAccessToken => value,
    };
    if !is_bearer_token(token) {
        return Err(RequestCredentialError::Malformed);
    }
    Ok(SecretString::from(token))
}

/// RFC 6750 `b64token`, bounded like every other token this crate reads.
fn is_bearer_token(token: &str) -> bool {
    let unpadded = token.trim_end_matches('=');
    !unpadded.is_empty()
        && token.len() <= MAX_TOKEN_BYTES
        && unpadded
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~+/".contains(&byte))
}
