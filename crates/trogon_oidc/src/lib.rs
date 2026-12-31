#![doc = include_str!("../README.md")]

mod claim_policy;
mod client_authentication;
mod constants;
mod jwks;
mod request_credential;
#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::net::IpAddr;
use std::str::FromStr;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ipnet::IpNet;
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use thiserror::Error;
use trogon_claims::ingest::jwt_payload_from_json;
pub use trogon_claims::{ClaimMatcher, ClaimType, WellKnownClaim};
use trogon_claims::{IngestError, RawClaims};

pub use crate::claim_policy::ClaimPolicy;
pub use crate::client_authentication::{ClientAuthentication, ClientSecret};
use crate::constants::{MAX_DISCOVERY_BYTES, MAX_TOKEN_BYTES, MAX_TOKEN_RESPONSE_BYTES, REQUEST_TIMEOUT};
use crate::jwks::JwksSource;
pub use crate::request_credential::{bearer_token, RequestCredential, RequestCredentialError};

/// The ways a deployment authenticates its callers.
///
/// A deployment has a browser sign-in, API bearer tokens, or both. Instances can
/// only be created through constructors or serde deserialization. Both paths
/// construct validated value objects, so a caller never needs to remember a
/// separate `validate` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthConfig {
    browser: Option<BrowserAuth>,
    bearer: Option<JwtConfig>,
}

/// How browser users sign in. One deployment has at most one owner of the
/// browser session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserAuth {
    /// The application runs the authorization-code flow.
    DirectOidc(DirectOidcConfig),
    /// A trusted reverse proxy signs users in and forwards a token.
    TrustedProxy(TrustedProxyConfig),
}

/// Validated settings for the browser authorization-code flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectOidcConfig {
    /// The OIDC issuer.
    pub issuer: Issuer,
    /// The registered OAuth client identifier.
    pub client_id: ClientId,
    /// The exact registered callback URI.
    pub redirect_uri: RedirectUri,
    /// The file holding the client secret, for a confidential client.
    pub client_secret_file: Option<ClientSecretFile>,
    /// The requested scopes.
    pub scopes: ScopeSet,
}

/// Validated settings for a trusted reverse-proxy token boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedProxyConfig {
    /// The OIDC issuer used to verify forwarded tokens.
    pub issuer: Issuer,
    /// The required token audience.
    pub audience: TokenAudience,
    /// The header in which the proxy forwards its token.
    pub token_header: TokenHeader,
    /// The networks the proxy connects from.
    pub trusted_proxy_networks: TrustedProxyNetworks,
}

/// Validated settings for API clients that send their own JWT bearer token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JwtConfig {
    /// The OIDC issuer used to verify bearer tokens.
    pub issuer: Issuer,
    /// The accepted token audiences.
    pub audiences: AudienceSet,
}

/// A validated HTTPS OIDC issuer URL.
///
/// Token issuers are compared as exact strings, so the configured spelling is kept
/// beside the parsed URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Issuer {
    value: String,
    url: Url,
}

/// A validated OIDC redirect URI.
///
/// Providers match redirect URIs as exact strings, so the registered spelling
/// is kept beside the parsed URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RedirectUri {
    value: String,
    url: Url,
}

/// A non-empty OAuth client identifier.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(String);

/// A non-empty path to a confidential client-secret file.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientSecretFile(String);

/// A non-empty token audience.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TokenAudience(String);

/// The only headers accepted for a trusted-proxy token boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenHeader {
    /// The standard HTTP Authorization header.
    Authorization,
    /// The explicit header used by the trusted proxy contract.
    XForwardedAccessToken,
}

/// A validated, non-empty set of OAuth scopes containing `openid`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeSet(Vec<String>);

/// A validated, non-empty set of trusted proxy IP networks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedProxyNetworks(Vec<IpNet>);

/// A validated, non-empty set of token audiences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudienceSet(Vec<TokenAudience>);

/// The reason a configured or advertised URL was not accepted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UrlError {
    /// The value is not a URL.
    #[error("the value is not a URL")]
    Parse(#[from] url::ParseError),
    /// The URL breaks the scheme, host, credential, query, or fragment rules.
    #[error("the URL breaks the OIDC URL rules")]
    Rejected,
}

/// Errors returned when an authentication value object is invalid.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AuthConfigError {
    /// The issuer must satisfy the HTTPS OIDC issuer rules.
    #[error("authentication issuer is invalid")]
    InvalidIssuer(#[source] UrlError),
    /// The direct browser callback must satisfy the redirect URI rules.
    #[error("direct OIDC redirect URI is invalid")]
    InvalidRedirectUri(#[source] UrlError),
    /// The OAuth client identifier is empty.
    #[error("OIDC client identifier is invalid")]
    InvalidClientId,
    /// An ID-token claim rule has an invalid name or value.
    #[error(transparent)]
    InvalidClaim(#[from] trogon_claims::ClaimMatcherError),
    /// Direct OIDC scopes must be non-empty and include `openid`.
    #[error("direct OIDC scopes are invalid")]
    InvalidScopes,
    /// The client-secret file path is empty.
    #[error("OIDC client-secret file path is invalid")]
    InvalidClientSecretFile,
    /// A token audience is empty.
    #[error("token audience is invalid")]
    InvalidAudience,
    /// The trusted-proxy token header is not an allowed header.
    #[error("trusted-proxy token header is invalid")]
    InvalidTokenHeader,
    /// A trusted-proxy network is not a CIDR network.
    #[error("trusted-proxy network is invalid")]
    InvalidTrustedProxyNetwork(#[from] ipnet::AddrParseError),
    /// The trusted-proxy network set is empty.
    #[error("at least one trusted-proxy network is required")]
    EmptyTrustedProxyNetworks,
    /// Neither browser sign-in nor bearer tokens are configured.
    #[error("browser or bearer authentication is required")]
    MissingAuthentication,
    /// Proxy and API client tokens would arrive in the same header.
    #[error("the trusted-proxy token header must not be Authorization when bearer tokens are accepted")]
    AmbiguousTokenHeader,
}

impl AuthConfig {
    /// Combine a browser sign-in and API bearer tokens. At least one is required.
    ///
    /// API clients send their token in `Authorization`, so a trusted proxy must
    /// forward its token in another header when both are configured. Otherwise
    /// the two could not be told apart.
    pub fn try_new(browser: Option<BrowserAuth>, bearer: Option<JwtConfig>) -> Result<Self, AuthConfigError> {
        match (&browser, &bearer) {
            (None, None) => Err(AuthConfigError::MissingAuthentication),
            (Some(BrowserAuth::TrustedProxy(proxy)), Some(_)) if proxy.token_header == TokenHeader::Authorization => {
                Err(AuthConfigError::AmbiguousTokenHeader)
            }
            _ => Ok(Self { browser, bearer }),
        }
    }

    /// Accept API bearer tokens in addition to the configured browser sign-in.
    pub fn with_bearer(self, bearer: JwtConfig) -> Result<Self, AuthConfigError> {
        Self::try_new(self.browser, Some(bearer))
    }

    /// Construct a configuration with only the browser authorization-code flow.
    pub fn direct_oidc<I, S>(
        issuer: impl AsRef<str>,
        client_id: impl AsRef<str>,
        redirect_uri: impl AsRef<str>,
        client_secret_file: Option<String>,
        scopes: I,
    ) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        DirectOidcConfig::try_new(issuer, client_id, redirect_uri, client_secret_file, scopes).map(Into::into)
    }

    /// Construct a configuration with only a trusted reverse-proxy sign-in.
    pub fn trusted_proxy<I, S>(
        issuer: impl AsRef<str>,
        audience: impl AsRef<str>,
        token_header: impl AsRef<str>,
        trusted_proxy_networks: I,
    ) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        TrustedProxyConfig::try_new(issuer, audience, token_header, trusted_proxy_networks).map(Into::into)
    }

    /// Construct a configuration with only API bearer tokens and no browser sign-in.
    pub fn jwt_only<I, S>(issuer: impl AsRef<str>, audiences: I) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        JwtConfig::try_new(issuer, audiences).map(Into::into)
    }

    /// Return the browser sign-in, when the deployment has one.
    pub fn browser(&self) -> Option<&BrowserAuth> {
        self.browser.as_ref()
    }

    /// Return the API bearer-token settings, when the deployment accepts them.
    pub fn bearer(&self) -> Option<&JwtConfig> {
        self.bearer.as_ref()
    }

    /// Return the direct OIDC settings, when the application owns browser sign-in.
    pub fn as_direct_oidc(&self) -> Option<&DirectOidcConfig> {
        match &self.browser {
            Some(BrowserAuth::DirectOidc(config)) => Some(config),
            _ => None,
        }
    }

    /// Return the trusted-proxy settings, when a proxy owns browser sign-in.
    pub fn as_trusted_proxy(&self) -> Option<&TrustedProxyConfig> {
        match &self.browser {
            Some(BrowserAuth::TrustedProxy(config)) => Some(config),
            _ => None,
        }
    }

    /// Return true when a request source is inside the configured proxy boundary.
    pub fn trusts_proxy_peer(&self, peer: IpAddr) -> bool {
        self.as_trusted_proxy()
            .is_some_and(|config| config.trusted_proxy_networks.contains(peer))
    }

    /// Return the header in which the trusted proxy forwards its token.
    pub fn proxy_token_header(&self) -> Option<&str> {
        self.as_trusted_proxy().map(|config| config.token_header.as_str())
    }
}

impl DirectOidcConfig {
    /// Construct validated settings for the browser authorization-code flow.
    pub fn try_new<I, S>(
        issuer: impl AsRef<str>,
        client_id: impl AsRef<str>,
        redirect_uri: impl AsRef<str>,
        client_secret_file: Option<String>,
        scopes: I,
    ) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Ok(Self {
            issuer: Issuer::try_new(issuer)?,
            client_id: ClientId::try_new(client_id)?,
            redirect_uri: RedirectUri::try_new(redirect_uri)?,
            client_secret_file: client_secret_file.map(ClientSecretFile::try_new).transpose()?,
            scopes: ScopeSet::try_new(scopes)?,
        })
    }
}

impl TrustedProxyConfig {
    /// Construct validated settings for a trusted reverse-proxy boundary.
    pub fn try_new<I, S>(
        issuer: impl AsRef<str>,
        audience: impl AsRef<str>,
        token_header: impl AsRef<str>,
        trusted_proxy_networks: I,
    ) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Ok(Self {
            issuer: Issuer::try_new(issuer)?,
            audience: TokenAudience::try_new(audience)?,
            token_header: TokenHeader::try_new(token_header)?,
            trusted_proxy_networks: TrustedProxyNetworks::try_new(trusted_proxy_networks)?,
        })
    }
}

impl JwtConfig {
    /// Construct validated settings for direct JWT bearer authentication.
    pub fn try_new<I, S>(issuer: impl AsRef<str>, audiences: I) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Ok(Self {
            issuer: Issuer::try_new(issuer)?,
            audiences: AudienceSet::try_new(audiences)?,
        })
    }
}

impl Issuer {
    /// Parse and validate an HTTPS OIDC issuer URL.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        let value = value.as_ref();
        let url = validate_issuer(value).map_err(AuthConfigError::InvalidIssuer)?;
        Ok(Self {
            value: value.to_owned(),
            url,
        })
    }

    /// Return the issuer exactly as it was configured.
    pub fn as_str(&self) -> &str {
        &self.value
    }

    /// Return the parsed issuer URL.
    pub fn as_url(&self) -> &Url {
        &self.url
    }
}

impl RedirectUri {
    /// Parse and validate an OIDC redirect URI.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        let value = value.as_ref();
        let url = validate_redirect_uri(value).map_err(AuthConfigError::InvalidRedirectUri)?;
        Ok(Self {
            value: value.to_owned(),
            url,
        })
    }

    /// Return the redirect URI exactly as it was registered.
    pub fn as_str(&self) -> &str {
        &self.value
    }

    /// Return the parsed redirect URL.
    pub fn as_url(&self) -> &Url {
        &self.url
    }
}

impl ClientId {
    /// Construct a non-empty OAuth client identifier.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        let value = value.as_ref();
        if value.trim().is_empty() {
            return Err(AuthConfigError::InvalidClientId);
        }
        Ok(Self(value.to_owned()))
    }

    /// Return the client identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl ClientSecretFile {
    /// Construct a non-empty client-secret file path.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        let value = value.as_ref();
        if value.trim().is_empty() {
            return Err(AuthConfigError::InvalidClientSecretFile);
        }
        Ok(Self(value.to_owned()))
    }

    /// Return the client-secret file path.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TokenAudience {
    /// Construct a non-empty token audience.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        let value = value.as_ref();
        if value.trim().is_empty() {
            return Err(AuthConfigError::InvalidAudience);
        }
        Ok(Self(value.to_owned()))
    }

    /// Return the audience.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TokenHeader {
    /// Parse one of the explicitly supported trusted-proxy token headers.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        match value.as_ref() {
            "Authorization" => Ok(Self::Authorization),
            "X-Forwarded-Access-Token" => Ok(Self::XForwardedAccessToken),
            _ => Err(AuthConfigError::InvalidTokenHeader),
        }
    }

    /// Return the HTTP header name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Authorization => "Authorization",
            Self::XForwardedAccessToken => "X-Forwarded-Access-Token",
        }
    }
}

impl FromStr for TokenHeader {
    type Err = AuthConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_new(value)
    }
}

impl TryFrom<&str> for TokenHeader {
    type Error = AuthConfigError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for TokenHeader {
    type Error = AuthConfigError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl ScopeSet {
    /// Construct a non-empty scope set containing the required `openid` scope.
    pub fn try_new<I, S>(scopes: I) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let scopes: Vec<String> = scopes.into_iter().map(|scope| scope.as_ref().to_owned()).collect();
        if scopes.is_empty()
            || !scopes.iter().any(|scope| scope == "openid")
            || scopes
                .iter()
                .any(|scope| scope.is_empty() || scope.contains(char::is_whitespace))
        {
            return Err(AuthConfigError::InvalidScopes);
        }
        Ok(Self(scopes))
    }

    /// Return the scopes in their configured order.
    pub fn as_slice(&self) -> &[String] {
        &self.0
    }
}

impl Default for ScopeSet {
    fn default() -> Self {
        Self(vec!["openid".to_owned()])
    }
}

impl TryFrom<Vec<String>> for ScopeSet {
    type Error = AuthConfigError;

    fn try_from(scopes: Vec<String>) -> Result<Self, Self::Error> {
        Self::try_new(scopes)
    }
}

impl TrustedProxyNetworks {
    /// Parse a non-empty set of trusted proxy CIDR networks.
    pub fn try_new<I, S>(networks: I) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let networks = networks
            .into_iter()
            .map(|network| IpNet::from_str(network.as_ref()))
            .collect::<Result<Vec<_>, _>>()?;
        Self::try_from(networks)
    }

    /// Return true when the address is inside one of the trusted networks.
    ///
    /// A dual-stack listener reports an IPv4 peer as an IPv4-mapped IPv6 address,
    /// so both spellings of the same peer are checked.
    pub fn contains(&self, peer: IpAddr) -> bool {
        let canonical = peer.to_canonical();
        self.0
            .iter()
            .any(|network| network.contains(&peer) || network.contains(&canonical))
    }

    /// Return the parsed trusted networks.
    pub fn as_slice(&self) -> &[IpNet] {
        &self.0
    }
}

impl TryFrom<Vec<String>> for TrustedProxyNetworks {
    type Error = AuthConfigError;

    fn try_from(networks: Vec<String>) -> Result<Self, Self::Error> {
        Self::try_new(networks)
    }
}

impl TryFrom<Vec<IpNet>> for TrustedProxyNetworks {
    type Error = AuthConfigError;

    fn try_from(networks: Vec<IpNet>) -> Result<Self, Self::Error> {
        if networks.is_empty() {
            return Err(AuthConfigError::EmptyTrustedProxyNetworks);
        }
        Ok(Self(networks))
    }
}

impl AudienceSet {
    /// Construct a non-empty set of token audiences.
    pub fn try_new<I, S>(audiences: I) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let audiences = audiences
            .into_iter()
            .map(|audience| TokenAudience::try_new(audience))
            .collect::<Result<Vec<_>, _>>()?;
        if audiences.is_empty() {
            return Err(AuthConfigError::InvalidAudience);
        }
        Ok(Self(audiences))
    }

    /// Return the configured audiences in their configured order.
    pub fn as_slice(&self) -> &[TokenAudience] {
        &self.0
    }
}

impl TryFrom<Vec<String>> for AudienceSet {
    type Error = AuthConfigError;

    fn try_from(audiences: Vec<String>) -> Result<Self, Self::Error> {
        Self::try_new(audiences)
    }
}

impl std::fmt::Display for Issuer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl AsRef<str> for Issuer {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for Issuer {
    type Err = AuthConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_new(value)
    }
}

impl TryFrom<&str> for Issuer {
    type Error = AuthConfigError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for Issuer {
    type Error = AuthConfigError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<Issuer> for Url {
    fn from(value: Issuer) -> Self {
        value.url
    }
}

impl std::fmt::Display for RedirectUri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl AsRef<str> for RedirectUri {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for RedirectUri {
    type Err = AuthConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_new(value)
    }
}

impl TryFrom<&str> for RedirectUri {
    type Error = AuthConfigError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for RedirectUri {
    type Error = AuthConfigError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<RedirectUri> for Url {
    fn from(value: RedirectUri) -> Self {
        value.url
    }
}

impl std::fmt::Display for ClientId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl AsRef<str> for ClientId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for ClientId {
    type Err = AuthConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_new(value)
    }
}

impl TryFrom<&str> for ClientId {
    type Error = AuthConfigError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for ClientId {
    type Error = AuthConfigError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<ClientId> for String {
    fn from(value: ClientId) -> Self {
        value.0
    }
}

impl std::fmt::Display for ClientSecretFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl AsRef<str> for ClientSecretFile {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for ClientSecretFile {
    type Err = AuthConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_new(value)
    }
}

impl TryFrom<&str> for ClientSecretFile {
    type Error = AuthConfigError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for ClientSecretFile {
    type Error = AuthConfigError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<ClientSecretFile> for String {
    fn from(value: ClientSecretFile) -> Self {
        value.0
    }
}

impl std::fmt::Display for TokenAudience {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl AsRef<str> for TokenAudience {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for TokenAudience {
    type Err = AuthConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_new(value)
    }
}

impl TryFrom<&str> for TokenAudience {
    type Error = AuthConfigError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for TokenAudience {
    type Error = AuthConfigError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<TokenAudience> for String {
    fn from(value: TokenAudience) -> Self {
        value.0
    }
}

impl From<DirectOidcConfig> for BrowserAuth {
    fn from(config: DirectOidcConfig) -> Self {
        Self::DirectOidc(config)
    }
}

impl From<TrustedProxyConfig> for BrowserAuth {
    fn from(config: TrustedProxyConfig) -> Self {
        Self::TrustedProxy(config)
    }
}

impl From<BrowserAuth> for AuthConfig {
    fn from(browser: BrowserAuth) -> Self {
        Self {
            browser: Some(browser),
            bearer: None,
        }
    }
}

impl From<DirectOidcConfig> for AuthConfig {
    fn from(config: DirectOidcConfig) -> Self {
        BrowserAuth::from(config).into()
    }
}

impl From<TrustedProxyConfig> for AuthConfig {
    fn from(config: TrustedProxyConfig) -> Self {
        BrowserAuth::from(config).into()
    }
}

impl From<JwtConfig> for AuthConfig {
    fn from(config: JwtConfig) -> Self {
        Self {
            browser: None,
            bearer: Some(config),
        }
    }
}

impl Serialize for AuthConfig {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        AuthConfigSerde {
            browser: self.browser.as_ref().map(BrowserAuthSerde::from),
            bearer: self.bearer.as_ref().map(JwtConfigSerde::from),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AuthConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let config = AuthConfigSerde::deserialize(deserializer)?;
        let browser = config.browser.map(BrowserAuth::try_from).transpose();
        let bearer = config.bearer.map(JwtConfig::try_from).transpose();
        Self::try_new(
            browser.map_err(serde::de::Error::custom)?,
            bearer.map_err(serde::de::Error::custom)?,
        )
        .map_err(serde::de::Error::custom)
    }
}

/// Unknown fields are rejected so that a misspelled section cannot silently
/// leave a sign-in method out.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AuthConfigSerde {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    browser: Option<BrowserAuthSerde>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bearer: Option<JwtConfigSerde>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum BrowserAuthSerde {
    DirectOidc {
        issuer: String,
        client_id: String,
        redirect_uri: String,
        #[serde(default)]
        client_secret_file: Option<String>,
        #[serde(default = "default_scopes")]
        scopes: Vec<String>,
    },
    TrustedProxy {
        issuer: String,
        audience: String,
        #[serde(default = "default_token_header")]
        token_header: String,
        trusted_proxy_networks: Vec<String>,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct JwtConfigSerde {
    issuer: String,
    audiences: Vec<String>,
}

impl From<&BrowserAuth> for BrowserAuthSerde {
    fn from(browser: &BrowserAuth) -> Self {
        match browser {
            BrowserAuth::DirectOidc(config) => Self::DirectOidc {
                issuer: config.issuer.as_str().to_owned(),
                client_id: config.client_id.as_str().to_owned(),
                redirect_uri: config.redirect_uri.as_str().to_owned(),
                client_secret_file: config.client_secret_file.as_ref().map(|path| path.as_str().to_owned()),
                scopes: config.scopes.as_slice().to_owned(),
            },
            BrowserAuth::TrustedProxy(config) => Self::TrustedProxy {
                issuer: config.issuer.as_str().to_owned(),
                audience: config.audience.as_str().to_owned(),
                token_header: config.token_header.as_str().to_owned(),
                trusted_proxy_networks: config
                    .trusted_proxy_networks
                    .as_slice()
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
            },
        }
    }
}

impl TryFrom<BrowserAuthSerde> for BrowserAuth {
    type Error = AuthConfigError;

    fn try_from(browser: BrowserAuthSerde) -> Result<Self, Self::Error> {
        match browser {
            BrowserAuthSerde::DirectOidc {
                issuer,
                client_id,
                redirect_uri,
                client_secret_file,
                scopes,
            } => DirectOidcConfig::try_new(issuer, client_id, redirect_uri, client_secret_file, scopes).map(Into::into),
            BrowserAuthSerde::TrustedProxy {
                issuer,
                audience,
                token_header,
                trusted_proxy_networks,
            } => TrustedProxyConfig::try_new(issuer, audience, token_header, trusted_proxy_networks).map(Into::into),
        }
    }
}

impl From<&JwtConfig> for JwtConfigSerde {
    fn from(config: &JwtConfig) -> Self {
        Self {
            issuer: config.issuer.as_str().to_owned(),
            audiences: config
                .audiences
                .as_slice()
                .iter()
                .map(|audience| audience.as_str().to_owned())
                .collect(),
        }
    }
}

impl TryFrom<JwtConfigSerde> for JwtConfig {
    type Error = AuthConfigError;

    fn try_from(config: JwtConfigSerde) -> Result<Self, Self::Error> {
        Self::try_new(config.issuer, config.audiences)
    }
}

fn default_scopes() -> Vec<String> {
    vec!["openid".to_owned()]
}

fn default_token_header() -> String {
    "X-Forwarded-Access-Token".to_owned()
}

impl Serialize for Issuer {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Issuer {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for RedirectUri {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for RedirectUri {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for ClientId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ClientId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for ClientSecretFile {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ClientSecretFile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for TokenAudience {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for TokenAudience {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for TokenHeader {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for TokenHeader {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for ScopeSet {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ScopeSet {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(Vec::<String>::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for TrustedProxyNetworks {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.0
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for TrustedProxyNetworks {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(Vec::<String>::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for AudienceSet {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AudienceSet {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_new(Vec::<String>::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// OIDC provider metadata from `/.well-known/openid-configuration`.
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderMetadata {
    /// The issuer identifier returned by the provider.
    pub issuer: String,
    /// Authorization endpoint.
    pub authorization_endpoint: String,
    /// Token endpoint.
    pub token_endpoint: String,
    /// JSON Web Key Set endpoint.
    pub jwks_uri: String,
    /// Supported response types, when advertised.
    #[serde(default)]
    pub response_types_supported: Vec<String>,
    /// Supported PKCE methods, when advertised.
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
    /// Supported ID-token signing algorithms, when advertised.
    #[serde(default)]
    pub id_token_signing_alg_values_supported: Vec<String>,
    /// Client authentication methods accepted by the token endpoint, when advertised.
    #[serde(default)]
    pub token_endpoint_auth_methods_supported: Vec<String>,
}

/// Immutable views of the same verified ID token. Only the OIDC verifier
/// constructs this value, after checking the authorization attempt.
pub struct VerifiedIdToken {
    client_id: String,
    claims: IdTokenClaims,
    raw: RawClaims,
}

impl VerifiedIdToken {
    /// OIDC fields bound to the authorization attempt.
    pub fn claims(&self) -> &IdTokenClaims {
        &self.claims
    }

    /// The original, duplicate-checked payload for typed claim queries and identity ingestion.
    pub fn raw_claims(&self) -> &RawClaims {
        &self.raw
    }
}

/// OIDC fields and additional claims. Deserialization alone does not verify a token.
#[derive(Clone, Debug, Deserialize)]
pub struct IdTokenClaims {
    /// The issuer claim.
    #[serde(rename = "iss")]
    pub issuer: String,
    /// The subject claim.
    #[serde(rename = "sub")]
    pub subject: String,
    /// The audience claim.
    #[serde(rename = "aud")]
    pub audience: Audience,
    /// The expiration time as a Unix timestamp.
    #[serde(rename = "exp")]
    pub expires_at: u64,
    /// The issued-at time as a Unix timestamp.
    #[serde(rename = "iat")]
    pub issued_at: u64,
    /// The authorization request nonce.
    pub nonce: Option<String>,
    /// The authorized party claim.
    pub azp: Option<String>,
    /// The authentication context class reference.
    pub acr: Option<String>,
    /// The authentication method references.
    #[serde(default)]
    pub amr: Vec<String>,
    /// The time authentication occurred.
    pub auth_time: Option<u64>,
    /// Provider-specific claims retained for service mapping.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// An ID-token audience, which may be a single client or a set of clients.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Audience {
    /// A single audience value.
    Single(String),
    /// Multiple audience values.
    Multiple(Vec<String>),
}

impl Audience {
    fn contains(&self, expected: &str) -> bool {
        match self {
            Self::Single(value) => value == expected,
            Self::Multiple(values) => values.iter().any(|value| value == expected),
        }
    }

    fn values(&self) -> &[String] {
        match self {
            Self::Single(value) => std::slice::from_ref(value),
            Self::Multiple(values) => values,
        }
    }

    fn same_recipients(&self, other: &Self) -> bool {
        self.values().iter().collect::<BTreeSet<_>>() == other.values().iter().collect::<BTreeSet<_>>()
    }

    fn has_multiple(&self) -> bool {
        matches!(self, Self::Multiple(values) if values.len() > 1)
    }
}

/// The token response returned by a code exchange or refresh grant.
#[derive(Clone, Debug, Deserialize)]
pub struct TokenResponse {
    /// The access token returned by the provider.
    pub access_token: SecretString,
    /// The access-token type, usually `Bearer`.
    pub token_type: String,
    /// The access-token lifetime in seconds.
    pub expires_in: Option<u64>,
    /// A refresh token, when the provider issued one.
    pub refresh_token: Option<SecretString>,
    /// The provider-issued ID token.
    pub id_token: Option<SecretString>,
    /// The granted scopes, when returned.
    pub scope: Option<String>,
}

/// A pending authorization-code attempt. Keep it server-side until callback.
#[derive(Clone, Deserialize, serde::Serialize)]
pub struct AuthorizationAttempt {
    issuer: String,
    url: Url,
    state: String,
    nonce: String,
    #[serde(serialize_with = "serialize_exposed")]
    code_verifier: SecretString,
    client_id: String,
    redirect_uri: String,
}

impl fmt::Debug for AuthorizationAttempt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthorizationAttempt")
            .field("issuer", &self.issuer)
            // The query carries the state and nonce.
            .field("endpoint", &&self.url[..url::Position::AfterPath])
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

/// The application stores the pending attempt server-side and needs the PKCE
/// verifier back at callback time.
fn serialize_exposed<S>(secret: &SecretString, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(secret.expose_secret())
}

impl AuthorizationAttempt {
    /// The URL to which the browser should be redirected.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// The state value to bind to the callback.
    pub fn state(&self) -> &str {
        &self.state
    }

    /// The nonce value expected in the ID token.
    pub fn nonce(&self) -> &str {
        &self.nonce
    }

    /// Validate a callback state before exchanging the code.
    pub fn validate_state(&self, received: &str) -> Result<(), OidcError> {
        if received == self.state {
            Ok(())
        } else {
            Err(OidcError::StateMismatch)
        }
    }
}

/// A reusable OIDC discovery and authorization-code client.
pub struct OidcClient {
    http: Client,
    metadata: ProviderMetadata,
    jwks: JwksSource,
}

impl OidcClient {
    /// Discover a provider from its configured HTTPS issuer.
    pub async fn discover(issuer: &str) -> Result<Self, OidcError> {
        Self::discover_with_client(secure_client()?, issuer).await
    }

    /// Discover a provider using an application-configured HTTP client.
    ///
    /// The caller must configure the client with HTTPS-only requests, disabled
    /// redirects, a total request timeout, and the intended proxy or trust roots
    /// before passing it here.
    pub async fn discover_with_client(http: Client, issuer: &str) -> Result<Self, OidcError> {
        let issuer_url = validate_issuer(issuer).map_err(OidcError::InvalidIssuer)?;
        let discovery_url = discovery_url(&issuer_url)?;
        let response = http.get(discovery_url).send().await?;
        let response = successful_response(response)?;
        let bytes = bounded_body(response, MAX_DISCOVERY_BYTES).await?;
        let metadata: ProviderMetadata = serde_json::from_slice(&bytes).map_err(OidcError::Metadata)?;
        // OpenID Connect Discovery section 4.3 requires the exact same string.
        if metadata.issuer != issuer {
            return Err(OidcError::IssuerMismatch);
        }
        Self::from_metadata_with_client(http, metadata)
    }

    /// Build a client from already fetched metadata.
    pub fn from_metadata(metadata: ProviderMetadata) -> Result<Self, OidcError> {
        Self::from_metadata_with_client(secure_client()?, metadata)
    }

    fn from_metadata_with_client(http: Client, metadata: ProviderMetadata) -> Result<Self, OidcError> {
        validate_issuer(&metadata.issuer).map_err(OidcError::InvalidIssuer)?;
        validate_endpoint(&metadata.authorization_endpoint).map_err(OidcError::InvalidEndpoint)?;
        validate_endpoint(&metadata.token_endpoint).map_err(OidcError::InvalidEndpoint)?;
        validate_endpoint(&metadata.jwks_uri).map_err(OidcError::InvalidEndpoint)?;
        if !metadata.response_types_supported.is_empty()
            && !metadata.response_types_supported.iter().any(|value| value == "code")
        {
            return Err(OidcError::AuthorizationCodeUnsupported);
        }
        if !metadata.code_challenge_methods_supported.is_empty()
            && !metadata
                .code_challenge_methods_supported
                .iter()
                .any(|value| value == "S256")
        {
            return Err(OidcError::PkceUnsupported);
        }
        let jwks = JwksSource::new(http.clone(), metadata.jwks_uri.clone());
        Ok(Self { http, metadata, jwks })
    }

    /// Return validated provider metadata.
    pub fn metadata(&self) -> &ProviderMetadata {
        &self.metadata
    }

    /// Start an authorization-code + PKCE request.
    pub fn authorization(
        &self,
        client_id: &str,
        redirect_uri: &str,
        scopes: &[&str],
    ) -> Result<AuthorizationAttempt, OidcError> {
        let state = random_value()?;
        let nonce = random_value()?;
        let code_verifier = random_value()?;
        self.authorization_with_values(client_id, redirect_uri, scopes, &state, &nonce, &code_verifier)
    }

    /// Build an authorization request from application-owned state bindings.
    ///
    /// This is for applications that already create and persist their own
    /// browser state, nonce, and PKCE verifier. The values are copied into the
    /// returned attempt and remain required during code exchange and ID-token
    /// verification.
    pub fn authorization_with_values(
        &self,
        client_id: &str,
        redirect_uri: &str,
        scopes: &[&str],
        state: &str,
        nonce: &str,
        code_verifier: &str,
    ) -> Result<AuthorizationAttempt, OidcError> {
        if client_id.trim().is_empty() {
            return Err(OidcError::MissingClientId);
        }
        validate_redirect_uri(redirect_uri).map_err(OidcError::InvalidRedirect)?;
        if scopes.is_empty()
            || !scopes.contains(&"openid")
            || scopes
                .iter()
                .any(|scope| scope.is_empty() || scope.contains(char::is_whitespace))
        {
            return Err(OidcError::InvalidScopes);
        }
        if state.is_empty()
            || nonce.is_empty()
            || !(43..=128).contains(&code_verifier.len())
            || !code_verifier
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~'))
        {
            return Err(OidcError::InvalidAuthorizationBinding);
        }
        let mut url = validate_endpoint(&self.metadata.authorization_endpoint).map_err(OidcError::InvalidEndpoint)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("scope", &scopes.join(" "))
            .append_pair("state", state)
            .append_pair("nonce", nonce)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        Ok(AuthorizationAttempt {
            issuer: self.metadata.issuer.clone(),
            url,
            state: state.to_owned(),
            nonce: nonce.to_owned(),
            code_verifier: code_verifier.into(),
            client_id: client_id.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
        })
    }

    /// Exchange a validated callback code for tokens.
    ///
    /// `client_authentication` must be the method the client is registered for.
    /// The attempt is rejected before any credential is sent when it was started
    /// with another provider.
    pub async fn exchange_code(
        &self,
        attempt: &AuthorizationAttempt,
        callback_state: &str,
        code: &str,
        client_authentication: &ClientAuthentication,
    ) -> Result<TokenResponse, OidcError> {
        self.validate_attempt_issuer(attempt)?;
        attempt.validate_state(callback_state)?;
        if code.trim().is_empty() {
            return Err(OidcError::MissingCode);
        }
        let form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", attempt.redirect_uri.as_str()),
            ("code_verifier", attempt.code_verifier.expose_secret()),
        ];
        self.request_tokens(&attempt.client_id, form, client_authentication)
            .await
    }

    /// Exchange a refresh token for new tokens under the original grant (RFC 6749 §6).
    ///
    /// Use the issuer, client ID and authentication method of the original exchange.
    /// Replace the stored refresh token when the response supplies a new one.
    /// If omitted, retain the original. Serialize refreshes for the same grant.
    pub async fn refresh_token(
        &self,
        client_id: &ClientId,
        refresh_token: &SecretString,
        client_authentication: &ClientAuthentication,
    ) -> Result<TokenResponse, OidcError> {
        let token = refresh_token.expose_secret();
        if token.trim().is_empty() {
            return Err(OidcError::MissingRefreshToken);
        }
        let form = vec![("grant_type", "refresh_token"), ("refresh_token", token)];
        self.request_tokens(client_id.as_str(), form, client_authentication)
            .await
    }

    async fn request_tokens<'a>(
        &self,
        client_id: &'a str,
        mut form: Vec<(&'static str, &'a str)>,
        client_authentication: &'a ClientAuthentication,
    ) -> Result<TokenResponse, OidcError> {
        let request = self.http.post(&self.metadata.token_endpoint);
        let request = client_authentication.apply(request, &mut form, client_id);
        let response = request.form(&form).send().await?;
        let response = successful_response(response)?;
        let bytes = bounded_body(response, MAX_TOKEN_RESPONSE_BYTES).await?;
        let tokens: TokenResponse = serde_json::from_slice(&bytes).map_err(OidcError::TokenResponse)?;
        if tokens
            .refresh_token
            .as_ref()
            .is_some_and(|value| value.expose_secret().trim().is_empty())
        {
            return Err(OidcError::MissingRefreshToken);
        }
        Ok(tokens)
    }

    /// Verify an ID token using the provider's cached JWKS and authorization attempt.
    pub async fn verify_id_token(
        &self,
        token: &str,
        attempt: &AuthorizationAttempt,
    ) -> Result<IdTokenClaims, OidcError> {
        self.verify_id_token_with_policy(token, attempt, &ClaimPolicy::default())
            .await
            .map(|verified| verified.claims)
    }

    /// Apply the claim policy to the verified ID token. A policy rejection
    /// never triggers a signing key refresh.
    pub async fn verify_id_token_with_policy(
        &self,
        token: &str,
        attempt: &AuthorizationAttempt,
        policy: &ClaimPolicy,
    ) -> Result<VerifiedIdToken, OidcError> {
        self.validate_attempt_issuer(attempt)?;
        if attempt.client_id.trim().is_empty() || attempt.nonce.is_empty() {
            return Err(OidcError::InvalidIdToken);
        }
        let verified = self.verify_signed_token(token, &attempt.client_id).await?;
        if verified.claims.nonce.as_deref() != Some(&attempt.nonce) || !policy.accepts(&verified.raw) {
            return Err(OidcError::InvalidIdToken);
        }
        Ok(verified)
    }

    /// Verify an ID token returned during refresh against the original sign-in
    /// (OpenID Connect Core §12.2). Retain the result of
    /// [Self::verify_id_token_with_policy] for the lifetime of the grant.
    /// The issuer may omit the nonce. If present it must match the original.
    pub async fn verify_refreshed_id_token(
        &self,
        token: &str,
        original: &VerifiedIdToken,
        policy: &ClaimPolicy,
    ) -> Result<VerifiedIdToken, OidcError> {
        let initial = &original.claims;
        if initial.issuer != self.metadata.issuer || initial.nonce.is_none() {
            return Err(OidcError::InvalidIdToken);
        }
        let verified = self.verify_signed_token(token, &original.client_id).await?;
        let claims = &verified.claims;
        if claims.subject != initial.subject
            || !claims.audience.same_recipients(&initial.audience)
            || claims.azp != initial.azp
            || (verified.raw.get_named("nonce").is_some() && claims.nonce != initial.nonce)
            || (verified.raw.get_named("auth_time").is_some() && claims.auth_time != initial.auth_time)
            || !policy.accepts(&verified.raw)
        {
            return Err(OidcError::InvalidIdToken);
        }
        Ok(verified)
    }

    async fn verify_signed_token(&self, token: &str, client_id: &str) -> Result<VerifiedIdToken, OidcError> {
        if token.is_empty() || token.len() > MAX_TOKEN_BYTES {
            return Err(OidcError::InvalidIdToken);
        }
        let keys = self.jwks.current().await?;
        match self.verify_id_token_with_jwks(token, client_id, keys.set()) {
            // The provider can start signing with a new key while the cache is fresh.
            Err(error) if may_need_newer_keys(&error, token) => {
                let keys = self.jwks.newer_than(&keys).await?;
                self.verify_id_token_with_jwks(token, client_id, keys.set())
            }
            result => result,
        }
    }

    fn validate_attempt_issuer(&self, attempt: &AuthorizationAttempt) -> Result<(), OidcError> {
        if attempt.issuer == self.metadata.issuer {
            Ok(())
        } else {
            Err(OidcError::AttemptIssuerMismatch)
        }
    }

    fn verify_id_token_with_jwks(
        &self,
        token: &str,
        client_id: &str,
        jwks: &jsonwebtoken::jwk::JwkSet,
    ) -> Result<VerifiedIdToken, OidcError> {
        let header = decode_header(token).map_err(OidcError::IdTokenVerification)?;
        if header
            .typ
            .as_deref()
            .is_some_and(|value| !value.eq_ignore_ascii_case("JWT"))
            || header.crit.is_some()
            || header.jku.is_some()
            || header.jwk.is_some()
            || header.x5u.is_some()
            || header.x5c.is_some()
            || header.enc.is_some()
            || header.zip.is_some()
            || header.extras.inner().contains_key("b64")
        {
            return Err(OidcError::InvalidIdToken);
        }
        let algorithm = match header.alg {
            Algorithm::ES256
            | Algorithm::RS256
            | Algorithm::RS384
            | Algorithm::RS512
            | Algorithm::PS256
            | Algorithm::PS384
            | Algorithm::PS512 => header.alg,
            _ => return Err(OidcError::UnsupportedAlgorithm),
        };
        if !self.metadata.id_token_signing_alg_values_supported.is_empty()
            && !self
                .metadata
                .id_token_signing_alg_values_supported
                .iter()
                .any(|value| value == algorithm_name(algorithm))
        {
            return Err(OidcError::UnsupportedAlgorithm);
        }
        let jwk = jwks::signing_key(jwks, header.kid.as_deref(), algorithm)?;
        let key = DecodingKey::from_jwk(jwk).map_err(OidcError::SigningKeyDecode)?;
        let mut validation = Validation::new(algorithm);
        validation.validate_nbf = true;
        validation.set_issuer(&[self.metadata.issuer.as_str()]);
        validation.set_audience(&[client_id]);
        validation.set_required_spec_claims(&["iss", "sub", "aud", "exp", "iat"]);
        let decoded = decode::<Box<RawValue>>(token, &key, &validation).map_err(OidcError::IdTokenVerification)?;
        let (claims, raw) = parse_id_token_claims(&decoded.claims)?;
        if !claims.audience.contains(client_id)
            || claims.azp.as_deref().is_some_and(|value| value != client_id)
            || (claims.audience.has_multiple() && claims.azp.as_deref() != Some(client_id))
        {
            return Err(OidcError::InvalidIdToken);
        }
        Ok(VerifiedIdToken {
            client_id: client_id.to_owned(),
            claims,
            raw,
        })
    }

    /// Fetch and cache the provider's JSON Web Key Set as JSON.
    ///
    /// Applications that need to map a verified OIDC subject into a
    /// product-specific identity can reuse this cached set with their own
    /// credential verifier without coupling to this crate's JSON Web Token
    /// library version. The document is the provider's own, so key metadata this
    /// crate does not recognize is preserved. The protocol validation remains
    /// owned by this client.
    pub async fn fetch_jwks_json(&self) -> Result<serde_json::Value, OidcError> {
        Ok(self.jwks.current().await?.document().clone())
    }
}

/// Errors returned by discovery, authorization, token exchange, or validation.
#[derive(Debug, Error)]
pub enum OidcError {
    /// HTTP transport or status failure.
    #[error("OIDC HTTP request failed")]
    Http(#[from] reqwest::Error),
    /// The provider returned a redirect or another non-success status.
    #[error("OIDC provider returned HTTP status {0}")]
    HttpStatus(reqwest::StatusCode),
    /// Metadata JSON was invalid.
    #[error("OIDC provider metadata was invalid")]
    Metadata(#[source] serde_json::Error),
    /// Token response JSON was invalid.
    #[error("OIDC token response was invalid")]
    TokenResponse(#[source] serde_json::Error),
    /// JWKS JSON was invalid.
    #[error("OIDC JSON Web Key Set was invalid")]
    Jwks(#[source] serde_json::Error),
    /// Issuer is not a valid HTTPS issuer.
    #[error("OIDC issuer must be an HTTPS URL without credentials, query, or fragment")]
    InvalidIssuer(#[source] UrlError),
    /// Discovery endpoint could not be constructed.
    #[error("OIDC discovery endpoint is invalid")]
    InvalidDiscoveryEndpoint(#[source] url::ParseError),
    /// Provider metadata issuer did not match configured issuer.
    #[error("OIDC metadata issuer did not match the configured issuer")]
    IssuerMismatch,
    /// Provider endpoint is not an acceptable HTTPS URL.
    #[error("OIDC provider endpoint is invalid")]
    InvalidEndpoint(#[source] UrlError),
    /// Provider did not advertise authorization-code support.
    #[error("OIDC provider does not support authorization code flow")]
    AuthorizationCodeUnsupported,
    /// Provider did not advertise S256 PKCE support.
    #[error("OIDC provider does not support S256 PKCE")]
    PkceUnsupported,
    /// Client ID is empty.
    #[error("OIDC client ID is required")]
    MissingClientId,
    /// Redirect URI is not acceptable.
    #[error("OIDC redirect URI is invalid")]
    InvalidRedirect(#[source] UrlError),
    /// OpenID scope was missing or malformed.
    #[error("OIDC scopes must include openid and contain no whitespace")]
    InvalidScopes,
    /// Secure randomness was unavailable.
    #[error("secure randomness was unavailable")]
    Randomness(#[from] getrandom::Error),
    /// Callback state did not match the authorization attempt.
    #[error("OIDC callback state did not match")]
    StateMismatch,
    /// The authorization attempt was started with another provider.
    #[error("OIDC authorization attempt belongs to another issuer")]
    AttemptIssuerMismatch,
    /// Authorization code was empty.
    #[error("OIDC authorization code is required")]
    MissingCode,
    /// Refresh token was empty.
    #[error("OIDC refresh token is required")]
    MissingRefreshToken,
    /// Client secret was empty when supplied.
    #[error("OIDC client secret cannot be empty")]
    InvalidClientSecret,
    /// Authorization state, nonce, or PKCE verifier was malformed.
    #[error("OIDC authorization bindings are invalid")]
    InvalidAuthorizationBinding,
    /// Response exceeded a bounded size.
    #[error("OIDC response was too large")]
    ResponseTooLarge,
    /// ID token broke the header, nonce, audience, or authorized-party rules.
    #[error("OIDC ID token was invalid")]
    InvalidIdToken,
    /// ID token could not be decoded, or its signature or registered claims were rejected.
    #[error("OIDC ID token verification failed")]
    IdTokenVerification(#[source] jsonwebtoken::errors::Error),
    /// ID token payload was ambiguous or had malformed registered claims.
    #[error("OIDC ID token payload was invalid")]
    IdTokenPayload(#[from] IngestError),
    /// ID token claims did not have the expected types.
    #[error("OIDC ID token claims were invalid")]
    IdTokenClaims(#[source] serde_json::Error),
    /// ID token algorithm was not accepted.
    #[error("OIDC ID token algorithm was not accepted")]
    UnsupportedAlgorithm,
    /// ID token did not identify a key and the JWKS did not have exactly one candidate.
    #[error("OIDC ID token key ID was missing and the signing key is ambiguous")]
    MissingKeyId,
    /// JWKS did not contain the requested key.
    #[error("OIDC ID token key ID was unknown")]
    UnknownKeyId,
    /// JWKS key could not be used for verification.
    #[error("OIDC signing key was invalid")]
    InvalidSigningKey,
    /// JWKS key material could not be decoded.
    #[error("OIDC signing key could not be decoded")]
    SigningKeyDecode(#[source] jsonwebtoken::errors::Error),
    /// The last JWKS request failed and the retry interval has not elapsed.
    #[error("OIDC JSON Web Key Set is temporarily unavailable")]
    JwksUnavailable,
}

fn secure_client() -> Result<Client, OidcError> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .no_proxy()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(OidcError::Http)
}

async fn bounded_body(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>, OidcError> {
    if response.content_length().is_some_and(|size| size > limit as u64) {
        return Err(OidcError::ResponseTooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > limit.saturating_sub(body.len()) {
            return Err(OidcError::ResponseTooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn successful_response(response: reqwest::Response) -> Result<reqwest::Response, OidcError> {
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(OidcError::HttpStatus(response.status()))
    }
}

/// Parse a URL under the rules shared by every OIDC URL.
///
/// URL parsing silently drops surrounding and embedded whitespace. Callers keep
/// and send the original string, so it must not contain any.
fn parse_url(value: &str) -> Result<Url, UrlError> {
    if value.contains(|character: char| character.is_whitespace() || character.is_control()) {
        return Err(UrlError::Rejected);
    }
    let url = Url::parse(value)?;
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err(UrlError::Rejected);
    }
    Ok(url)
}

fn validate_issuer(value: &str) -> Result<Url, UrlError> {
    let url = parse_url(value)?;
    if url.scheme() != "https" || url.query().is_some() {
        return Err(UrlError::Rejected);
    }
    Ok(url)
}

fn discovery_url(issuer: &Url) -> Result<Url, OidcError> {
    let mut base = issuer.clone();
    let path = base.path();
    if !path.ends_with('/') {
        base.set_path(&format!("{path}/"));
    }
    base.join(".well-known/openid-configuration")
        .map_err(OidcError::InvalidDiscoveryEndpoint)
}

fn validate_endpoint(value: &str) -> Result<Url, UrlError> {
    let url = parse_url(value)?;
    if url.scheme() != "https" {
        return Err(UrlError::Rejected);
    }
    Ok(url)
}

fn validate_redirect_uri(value: &str) -> Result<Url, UrlError> {
    let url = parse_url(value)?;
    let loopback = url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if url.scheme() != "https" && !loopback {
        return Err(UrlError::Rejected);
    }
    Ok(url)
}

fn random_value() -> Result<String, OidcError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn algorithm_name(value: Algorithm) -> &'static str {
    match value {
        Algorithm::ES256 => "ES256",
        Algorithm::RS256 => "RS256",
        Algorithm::RS384 => "RS384",
        Algorithm::RS512 => "RS512",
        Algorithm::PS256 => "PS256",
        Algorithm::PS384 => "PS384",
        Algorithm::PS512 => "PS512",
        _ => "",
    }
}

/// Whether a verification failure could come from a key set that predates a key
/// rotation.
fn may_need_newer_keys(error: &OidcError, token: &str) -> bool {
    match error {
        OidcError::UnknownKeyId | OidcError::MissingKeyId => true,
        // Without a key ID, a replaced key is only visible as a bad signature.
        OidcError::IdTokenVerification(source) => {
            matches!(source.kind(), ErrorKind::InvalidSignature)
                && decode_header(token).is_ok_and(|header| header.kid.is_none())
        }
        _ => false,
    }
}

fn parse_id_token_claims(payload: &RawValue) -> Result<(IdTokenClaims, RawClaims), OidcError> {
    let raw = jwt_payload_from_json(payload)?;
    let claims = serde_json::from_str(payload.get()).map_err(OidcError::IdTokenClaims)?;
    Ok((claims, raw))
}
