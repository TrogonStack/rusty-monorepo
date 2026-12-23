#![doc = include_str!("../README.md")]

use std::collections::BTreeMap;
use std::fmt;
use std::net::IpAddr;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ipnet::IpNet;
use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, Jwk, KeyAlgorithm, KeyOperations, PublicKeyUse};
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::RwLock;

const JWKS_CACHE_TTL: Duration = Duration::from_secs(300);
const MAX_DISCOVERY_BYTES: usize = 1024 * 1024;
const MAX_JWKS_BYTES: usize = 1024 * 1024;
const MAX_TOKEN_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_TOKEN_BYTES: usize = 128 * 1024;

/// The authentication boundary selected by an application deployment.
///
/// Instances can only be created through the mode constructors or through
/// serde deserialization. Both paths construct validated value objects, so a
/// caller never needs to remember a separate `validate` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthConfig {
    mode: AuthModeConfig,
}

/// The deployment mode represented by an [`AuthConfig`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthMode {
    /// Browser sign-in through an OIDC authorization server.
    DirectOidc,
    /// A trusted reverse proxy forwards a bearer token for verification.
    TrustedProxy,
    /// API bearer authentication with no browser login surface.
    JwtOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AuthModeConfig {
    DirectOidc(DirectOidcConfig),
    TrustedProxy(TrustedProxyConfig),
    JwtOnly(JwtOnlyConfig),
}

/// Validated settings for the browser authorization-code flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectOidcConfig {
    issuer: Issuer,
    client_id: ClientId,
    redirect_uri: RedirectUri,
    client_secret_file: Option<ClientSecretFile>,
    scopes: ScopeSet,
}

/// Validated settings for a trusted reverse-proxy token boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedProxyConfig {
    issuer: Issuer,
    audience: TokenAudience,
    token_header: TokenHeader,
    trusted_proxy_networks: TrustedProxyNetworks,
}

/// Validated settings for direct JWT bearer authentication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JwtOnlyConfig {
    issuer: Issuer,
    audiences: AudienceSet,
}

/// A validated HTTPS OIDC issuer URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Issuer(Url);

/// A validated OIDC redirect URI.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RedirectUri(Url);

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

/// Errors returned when an authentication value object is invalid.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AuthConfigError {
    /// The issuer must satisfy the HTTPS OIDC issuer rules.
    #[error("authentication issuer is invalid")]
    InvalidIssuer,
    /// The direct browser callback must satisfy the redirect URI rules.
    #[error("direct OIDC redirect URI is invalid")]
    InvalidRedirectUri,
    /// The OAuth client identifier is empty.
    #[error("OIDC client identifier is invalid")]
    InvalidClientId,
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
    /// The trusted-proxy network set is empty or contains an invalid network.
    #[error("trusted-proxy networks are invalid")]
    InvalidTrustedProxyNetworks,
}

impl AuthConfig {
    /// Construct the browser authorization-code flow configuration.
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

    /// Construct the trusted reverse-proxy token configuration.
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

    /// Construct the direct JWT bearer-token configuration.
    pub fn jwt_only<I, S>(issuer: impl AsRef<str>, audiences: I) -> Result<Self, AuthConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        JwtOnlyConfig::try_new(issuer, audiences).map(Into::into)
    }

    /// Return the selected deployment mode.
    pub fn mode(&self) -> AuthMode {
        match &self.mode {
            AuthModeConfig::DirectOidc(_) => AuthMode::DirectOidc,
            AuthModeConfig::TrustedProxy(_) => AuthMode::TrustedProxy,
            AuthModeConfig::JwtOnly(_) => AuthMode::JwtOnly,
        }
    }

    /// Return the direct OIDC settings, when this is a direct OIDC config.
    pub fn as_direct_oidc(&self) -> Option<&DirectOidcConfig> {
        match &self.mode {
            AuthModeConfig::DirectOidc(config) => Some(config),
            _ => None,
        }
    }

    /// Return the trusted-proxy settings, when this is a trusted-proxy config.
    pub fn as_trusted_proxy(&self) -> Option<&TrustedProxyConfig> {
        match &self.mode {
            AuthModeConfig::TrustedProxy(config) => Some(config),
            _ => None,
        }
    }

    /// Return the JWT-only settings, when this is a JWT-only config.
    pub fn as_jwt_only(&self) -> Option<&JwtOnlyConfig> {
        match &self.mode {
            AuthModeConfig::JwtOnly(config) => Some(config),
            _ => None,
        }
    }

    /// Return true when a request source is inside the configured proxy boundary.
    pub fn trusts_proxy_peer(&self, peer: IpAddr) -> bool {
        self.as_trusted_proxy()
            .is_some_and(|config| config.trusted_proxy_networks.contains(peer))
    }

    /// Return the bearer header configured for a trusted proxy deployment.
    pub fn token_header(&self) -> Option<&str> {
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

    /// Return the OIDC issuer.
    pub fn issuer(&self) -> &Issuer {
        &self.issuer
    }

    /// Return the registered OAuth client identifier.
    pub fn client_id(&self) -> &ClientId {
        &self.client_id
    }

    /// Return the exact registered callback URI.
    pub fn redirect_uri(&self) -> &RedirectUri {
        &self.redirect_uri
    }

    /// Return the optional confidential client-secret file path.
    pub fn client_secret_file(&self) -> Option<&ClientSecretFile> {
        self.client_secret_file.as_ref()
    }

    /// Return the requested scopes.
    pub fn scopes(&self) -> &ScopeSet {
        &self.scopes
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

    /// Return the OIDC issuer used to verify forwarded tokens.
    pub fn issuer(&self) -> &Issuer {
        &self.issuer
    }

    /// Return the required token audience.
    pub fn audience(&self) -> &TokenAudience {
        &self.audience
    }

    /// Return the configured token header.
    pub fn token_header(&self) -> TokenHeader {
        self.token_header
    }

    /// Return the trusted proxy network set.
    pub fn trusted_proxy_networks(&self) -> &TrustedProxyNetworks {
        &self.trusted_proxy_networks
    }
}

impl JwtOnlyConfig {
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

    /// Return the OIDC issuer used to verify bearer tokens.
    pub fn issuer(&self) -> &Issuer {
        &self.issuer
    }

    /// Return the accepted token audiences.
    pub fn audiences(&self) -> &AudienceSet {
        &self.audiences
    }
}

impl Issuer {
    /// Parse and validate an HTTPS OIDC issuer URL.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        validate_issuer(value.as_ref())
            .map(Self)
            .map_err(|_| AuthConfigError::InvalidIssuer)
    }

    /// Return the issuer URL as a string.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Return the parsed issuer URL.
    pub fn as_url(&self) -> &Url {
        &self.0
    }
}

impl RedirectUri {
    /// Parse and validate an OIDC redirect URI.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self, AuthConfigError> {
        Url::parse(value.as_ref())
            .ok()
            .filter(valid_redirect_url)
            .map(Self)
            .ok_or(AuthConfigError::InvalidRedirectUri)
    }

    /// Return the redirect URI as a string.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Return the parsed redirect URL.
    pub fn as_url(&self) -> &Url {
        &self.0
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
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AuthConfigError::InvalidTrustedProxyNetworks)?;
        if networks.is_empty() {
            return Err(AuthConfigError::InvalidTrustedProxyNetworks);
        }
        Ok(Self(networks))
    }

    /// Return true when the address is inside one of the trusted networks.
    pub fn contains(&self, peer: IpAddr) -> bool {
        self.0.iter().any(|network| network.contains(&peer))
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
            return Err(AuthConfigError::InvalidTrustedProxyNetworks);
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
        value.0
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
        value.0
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

impl From<DirectOidcConfig> for AuthConfig {
    fn from(config: DirectOidcConfig) -> Self {
        Self {
            mode: AuthModeConfig::DirectOidc(config),
        }
    }
}

impl From<TrustedProxyConfig> for AuthConfig {
    fn from(config: TrustedProxyConfig) -> Self {
        Self {
            mode: AuthModeConfig::TrustedProxy(config),
        }
    }
}

impl From<JwtOnlyConfig> for AuthConfig {
    fn from(config: JwtOnlyConfig) -> Self {
        Self {
            mode: AuthModeConfig::JwtOnly(config),
        }
    }
}

impl Serialize for AuthConfig {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match &self.mode {
            AuthModeConfig::DirectOidc(config) => AuthConfigSerde::DirectOidc {
                issuer: config.issuer.as_str().to_owned(),
                client_id: config.client_id.as_str().to_owned(),
                redirect_uri: config.redirect_uri.as_str().to_owned(),
                client_secret_file: config.client_secret_file.as_ref().map(|path| path.as_str().to_owned()),
                scopes: config.scopes.as_slice().to_owned(),
            },
            AuthModeConfig::TrustedProxy(config) => AuthConfigSerde::TrustedProxy {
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
            AuthModeConfig::JwtOnly(config) => AuthConfigSerde::JwtOnly {
                issuer: config.issuer.as_str().to_owned(),
                audiences: config
                    .audiences
                    .as_slice()
                    .iter()
                    .map(|audience| audience.as_str().to_owned())
                    .collect(),
            },
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AuthConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match AuthConfigSerde::deserialize(deserializer)? {
            AuthConfigSerde::DirectOidc {
                issuer,
                client_id,
                redirect_uri,
                client_secret_file,
                scopes,
            } => AuthConfig::direct_oidc(issuer, client_id, redirect_uri, client_secret_file, scopes),
            AuthConfigSerde::TrustedProxy {
                issuer,
                audience,
                token_header,
                trusted_proxy_networks,
            } => AuthConfig::trusted_proxy(issuer, audience, token_header, trusted_proxy_networks),
            AuthConfigSerde::JwtOnly { issuer, audiences } => AuthConfig::jwt_only(issuer, audiences),
        }
        .map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
enum AuthConfigSerde {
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
    JwtOnly {
        issuer: String,
        audiences: Vec<String>,
    },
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
}

/// An OIDC ID token after signature and claim validation.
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

    fn has_multiple(&self) -> bool {
        matches!(self, Self::Multiple(values) if values.len() > 1)
    }
}

/// The token response returned by the authorization-code exchange.
#[derive(Clone, Deserialize)]
pub struct TokenResponse {
    /// The access token returned by the provider.
    #[serde(default)]
    pub access_token: String,
    /// The access-token type, usually `Bearer`.
    #[serde(default)]
    pub token_type: String,
    /// The access-token lifetime in seconds.
    pub expires_in: Option<u64>,
    /// A refresh token, when the provider issued one.
    pub refresh_token: Option<String>,
    /// The provider-issued ID token.
    pub id_token: Option<String>,
    /// The granted scopes, when returned.
    pub scope: Option<String>,
}

impl fmt::Debug for TokenResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TokenResponse")
            .field("token_type", &self.token_type)
            .field("expires_in", &self.expires_in)
            .field("has_refresh_token", &self.refresh_token.is_some())
            .field("has_id_token", &self.id_token.is_some())
            .field("scope", &self.scope)
            .finish_non_exhaustive()
    }
}

/// A pending authorization-code attempt. Keep it server-side until callback.
#[derive(Clone, Deserialize, serde::Serialize)]
pub struct AuthorizationAttempt {
    url: Url,
    state: String,
    nonce: String,
    code_verifier: String,
    client_id: String,
    redirect_uri: String,
}

impl fmt::Debug for AuthorizationAttempt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthorizationAttempt")
            .field("url", &self.url)
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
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

#[derive(Clone)]
struct JwksCache {
    fetched_at: Instant,
    set: jsonwebtoken::jwk::JwkSet,
}

/// A reusable OIDC discovery and authorization-code client.
pub struct OidcClient {
    http: Client,
    metadata: ProviderMetadata,
    jwks: Arc<RwLock<Option<JwksCache>>>,
}

impl OidcClient {
    /// Discover a provider from its configured HTTPS issuer.
    pub async fn discover(issuer: &str) -> Result<Self, OidcError> {
        Self::discover_with_client(secure_client()?, issuer).await
    }

    /// Discover a provider using an application-configured HTTP client.
    ///
    /// The caller must configure the client with HTTPS-only requests, disabled
    /// redirects, and the intended proxy or trust roots before passing it here.
    pub async fn discover_with_client(http: Client, issuer: &str) -> Result<Self, OidcError> {
        let issuer_url = validate_issuer(issuer)?;
        let discovery_url = discovery_url(&issuer_url)?;
        let response = http.get(discovery_url).send().await.map_err(OidcError::Http)?;
        let response = successful_response(response)?;
        let bytes = bounded_body(response, MAX_DISCOVERY_BYTES).await?;
        let metadata: ProviderMetadata = serde_json::from_slice(&bytes).map_err(OidcError::Metadata)?;
        Self::from_metadata_with_client(http, issuer_url, metadata)
    }

    /// Build a client from already fetched metadata.
    pub fn from_metadata(metadata: ProviderMetadata) -> Result<Self, OidcError> {
        let client = secure_client()?;
        let issuer = validate_issuer(&metadata.issuer)?;
        Self::from_metadata_with_client(client, issuer, metadata)
    }

    fn from_metadata_with_client(
        http: Client,
        configured_issuer: Url,
        metadata: ProviderMetadata,
    ) -> Result<Self, OidcError> {
        if validate_issuer(&metadata.issuer)? != configured_issuer {
            return Err(OidcError::IssuerMismatch);
        }
        validate_endpoint(&metadata.authorization_endpoint)?;
        validate_endpoint(&metadata.token_endpoint)?;
        validate_endpoint(&metadata.jwks_uri)?;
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
        Ok(Self {
            http,
            metadata,
            jwks: Arc::new(RwLock::new(None)),
        })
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
        validate_redirect_uri(redirect_uri)?;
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
        let endpoint = Url::parse(&self.metadata.authorization_endpoint).map_err(|_| OidcError::InvalidEndpoint)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));
        let mut url = endpoint;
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
            url,
            state: state.to_owned(),
            nonce: nonce.to_owned(),
            code_verifier: code_verifier.to_owned(),
            client_id: client_id.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
        })
    }

    /// Exchange a validated callback code for tokens.
    pub async fn exchange_code(
        &self,
        attempt: &AuthorizationAttempt,
        callback_state: &str,
        code: &str,
        client_secret: Option<&str>,
    ) -> Result<TokenResponse, OidcError> {
        attempt.validate_state(callback_state)?;
        if code.trim().is_empty() {
            return Err(OidcError::MissingCode);
        }
        let mut form = vec![
            ("grant_type", "authorization_code".to_owned()),
            ("code", code.to_owned()),
            ("redirect_uri", attempt.redirect_uri.clone()),
            ("client_id", attempt.client_id.clone()),
            ("code_verifier", attempt.code_verifier.clone()),
        ];
        if let Some(secret) = client_secret {
            if secret.is_empty() {
                return Err(OidcError::InvalidClientSecret);
            }
            form.push(("client_secret", secret.to_owned()));
        }
        let response = self
            .http
            .post(&self.metadata.token_endpoint)
            .form(&form)
            .send()
            .await
            .map_err(OidcError::Http)?;
        let response = successful_response(response)?;
        let bytes = bounded_body(response, MAX_TOKEN_RESPONSE_BYTES).await?;
        serde_json::from_slice(&bytes).map_err(OidcError::TokenResponse)
    }

    /// Verify an ID token using the provider's cached JWKS and authorization attempt.
    pub async fn verify_id_token(
        &self,
        token: &str,
        attempt: &AuthorizationAttempt,
    ) -> Result<IdTokenClaims, OidcError> {
        if token.is_empty()
            || token.len() > MAX_TOKEN_BYTES
            || attempt.client_id.trim().is_empty()
            || attempt.nonce.is_empty()
        {
            return Err(OidcError::InvalidIdToken);
        }
        let jwks = self.jwks().await?;
        self.verify_id_token_with_jwks(token, &attempt.client_id, &attempt.nonce, &jwks)
    }

    fn verify_id_token_with_jwks(
        &self,
        token: &str,
        client_id: &str,
        expected_nonce: &str,
        jwks: &jsonwebtoken::jwk::JwkSet,
    ) -> Result<IdTokenClaims, OidcError> {
        let header = decode_header(token).map_err(|_| OidcError::InvalidIdToken)?;
        if !header
            .typ
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case("JWT"))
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
            Algorithm::ES256 | Algorithm::RS256 => header.alg,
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
        let kid = header.kid.ok_or(OidcError::MissingKeyId)?;
        let mut keys = jwks
            .keys
            .iter()
            .filter(|jwk| jwk.common.key_id.as_deref() == Some(kid.as_str()));
        let jwk = keys.next().ok_or(OidcError::UnknownKeyId)?;
        if keys.next().is_some() || !eligible_jwk(jwk, algorithm) {
            return Err(OidcError::InvalidSigningKey);
        }
        let key = DecodingKey::from_jwk(jwk).map_err(|_| OidcError::InvalidSigningKey)?;
        let mut validation = Validation::new(algorithm);
        validation.set_issuer(&[self.metadata.issuer.as_str()]);
        validation.set_audience(&[client_id]);
        validation.set_required_spec_claims(&["iss", "sub", "aud", "exp", "iat"]);
        let decoded = decode::<Box<RawValue>>(token, &key, &validation).map_err(|_| OidcError::InvalidIdToken)?;
        let claims = parse_id_token_claims(&decoded.claims)?;
        if claims.nonce.as_deref() != Some(expected_nonce)
            || !claims.audience.contains(client_id)
            || claims.azp.as_deref().is_some_and(|value| value != client_id)
            || (claims.audience.has_multiple() && claims.azp.as_deref() != Some(client_id))
        {
            return Err(OidcError::InvalidIdToken);
        }
        Ok(claims)
    }

    async fn jwks(&self) -> Result<jsonwebtoken::jwk::JwkSet, OidcError> {
        if let Some(cache) = self.jwks.read().await.as_ref() {
            if cache.fetched_at.elapsed() < JWKS_CACHE_TTL {
                return Ok(cache.set.clone());
            }
        }
        let response = self
            .http
            .get(&self.metadata.jwks_uri)
            .send()
            .await
            .map_err(OidcError::Http)?;
        let response = successful_response(response)?;
        let bytes = bounded_body(response, MAX_JWKS_BYTES).await?;
        let set: jsonwebtoken::jwk::JwkSet = serde_json::from_slice(&bytes).map_err(OidcError::Jwks)?;
        *self.jwks.write().await = Some(JwksCache {
            fetched_at: Instant::now(),
            set: set.clone(),
        });
        Ok(set)
    }

    /// Fetch and cache the provider's JSON Web Key Set as JSON.
    ///
    /// Applications that need to map a verified OIDC subject into a
    /// product-specific identity can reuse this cached set with their own
    /// credential verifier without coupling to this crate's JSON Web Token
    /// library version. The protocol validation remains owned by this client.
    pub async fn fetch_jwks_json(&self) -> Result<serde_json::Value, OidcError> {
        serde_json::to_value(self.jwks().await?).map_err(OidcError::Jwks)
    }
}

/// Errors returned by discovery, authorization, token exchange, or validation.
#[derive(Debug, Error)]
pub enum OidcError {
    /// HTTP transport or status failure.
    #[error("OIDC HTTP request failed")]
    Http(#[source] reqwest::Error),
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
    InvalidIssuer,
    /// Discovery endpoint could not be constructed.
    #[error("OIDC discovery endpoint is invalid")]
    InvalidDiscoveryEndpoint,
    /// Provider metadata issuer did not match configured issuer.
    #[error("OIDC metadata issuer did not match the configured issuer")]
    IssuerMismatch,
    /// Provider endpoint is not an acceptable HTTPS URL.
    #[error("OIDC provider endpoint is invalid")]
    InvalidEndpoint,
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
    InvalidRedirect,
    /// OpenID scope was missing or malformed.
    #[error("OIDC scopes must include openid and contain no whitespace")]
    InvalidScopes,
    /// Secure randomness was unavailable.
    #[error("secure randomness was unavailable")]
    Randomness(#[source] getrandom::Error),
    /// Callback state did not match the authorization attempt.
    #[error("OIDC callback state did not match")]
    StateMismatch,
    /// Authorization code was empty.
    #[error("OIDC authorization code is required")]
    MissingCode,
    /// Client secret was empty when supplied.
    #[error("OIDC client secret cannot be empty")]
    InvalidClientSecret,
    /// Authorization state, nonce, or PKCE verifier was malformed.
    #[error("OIDC authorization bindings are invalid")]
    InvalidAuthorizationBinding,
    /// Response exceeded a bounded size.
    #[error("OIDC response was too large")]
    ResponseTooLarge,
    /// ID token was malformed or failed validation.
    #[error("OIDC ID token was invalid")]
    InvalidIdToken,
    /// ID token algorithm was not accepted.
    #[error("OIDC ID token algorithm was not accepted")]
    UnsupportedAlgorithm,
    /// ID token did not identify a key.
    #[error("OIDC ID token key ID was missing")]
    MissingKeyId,
    /// JWKS did not contain the requested key.
    #[error("OIDC ID token key ID was unknown")]
    UnknownKeyId,
    /// JWKS key could not be used for verification.
    #[error("OIDC signing key was invalid")]
    InvalidSigningKey,
}

fn secure_client() -> Result<Client, OidcError> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .no_proxy()
        .build()
        .map_err(OidcError::Http)
}

async fn bounded_body(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>, OidcError> {
    if response.content_length().is_some_and(|size| size > limit as u64) {
        return Err(OidcError::ResponseTooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(OidcError::Http)? {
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

fn validate_issuer(value: &str) -> Result<Url, OidcError> {
    let url = Url::parse(value).map_err(|_| OidcError::InvalidIssuer)?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(OidcError::InvalidIssuer);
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
        .map_err(|_| OidcError::InvalidDiscoveryEndpoint)
}

fn validate_endpoint(value: &str) -> Result<(), OidcError> {
    let url = Url::parse(value).map_err(|_| OidcError::InvalidEndpoint)?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(OidcError::InvalidEndpoint);
    }
    Ok(())
}

fn validate_redirect_uri(value: &str) -> Result<(), OidcError> {
    Url::parse(value)
        .ok()
        .filter(valid_redirect_url)
        .map(|_| ())
        .ok_or(OidcError::InvalidRedirect)
}

fn valid_redirect_url(url: &Url) -> bool {
    let loopback = url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (url.scheme() != "https" && !loopback)
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    true
}

fn random_value() -> Result<String, OidcError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(OidcError::Randomness)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn algorithm_name(value: Algorithm) -> &'static str {
    match value {
        Algorithm::ES256 => "ES256",
        Algorithm::RS256 => "RS256",
        _ => "",
    }
}

fn eligible_jwk(jwk: &Jwk, algorithm: Algorithm) -> bool {
    let common = &jwk.common;
    if !matches!(common.public_key_use, None | Some(PublicKeyUse::Signature))
        || common
            .key_operations
            .as_ref()
            .is_some_and(|operations| !operations.contains(&KeyOperations::Verify))
        || common
            .key_algorithm
            .is_some_and(|key_algorithm| key_algorithm != KeyAlgorithm::from(algorithm))
    {
        return false;
    }
    match (algorithm, &jwk.algorithm) {
        (Algorithm::ES256, AlgorithmParameters::EllipticCurve(parameters)) => parameters.curve == EllipticCurve::P256,
        (Algorithm::RS256, AlgorithmParameters::RSA(_)) => true,
        _ => false,
    }
}

fn parse_id_token_claims(payload: &RawValue) -> Result<IdTokenClaims, OidcError> {
    trogon_claims::ingest::jwt_payload_from_json(payload).map_err(|_| OidcError::InvalidIdToken)?;
    serde_json::from_str(payload.get()).map_err(|_| OidcError::InvalidIdToken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::jwk::{Jwk, JwkSet};
    use jsonwebtoken::{encode, EncodingKey, Header};
    use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
    use serde_json::json;

    fn metadata() -> ProviderMetadata {
        ProviderMetadata {
            issuer: "https://issuer.example".to_owned(),
            authorization_endpoint: "https://issuer.example/authorize".to_owned(),
            token_endpoint: "https://issuer.example/token".to_owned(),
            jwks_uri: "https://issuer.example/jwks".to_owned(),
            response_types_supported: vec!["code".to_owned()],
            code_challenge_methods_supported: vec!["S256".to_owned()],
            id_token_signing_alg_values_supported: vec!["ES256".to_owned()],
        }
    }

    #[test]
    fn authorization_binds_state_nonce_and_pkce() {
        let client = OidcClient::from_metadata(metadata()).expect("metadata");
        let attempt = client
            .authorization("console", "https://console.example/callback", &["openid", "profile"])
            .expect("authorization");
        let query = attempt.url().query().expect("query");
        assert!(query.contains("response_type=code"));
        assert!(query.contains("code_challenge_method=S256"));
        assert!(query.contains("client_id=console"));
        assert!(!attempt.state().is_empty());
        assert!(!attempt.nonce().is_empty());
        assert!(attempt.validate_state(attempt.state()).is_ok());
        assert!(matches!(attempt.validate_state("wrong"), Err(OidcError::StateMismatch)));
        let restored: AuthorizationAttempt =
            serde_json::from_str(&serde_json::to_string(&attempt).expect("serialize attempt"))
                .expect("deserialize attempt");
        assert_eq!(restored.url(), attempt.url());
        assert_eq!(restored.state(), attempt.state());
        assert_eq!(restored.nonce(), attempt.nonce());
    }

    #[test]
    fn rejects_http_issuer_and_non_loopback_redirect() {
        assert!(matches!(
            OidcClient::from_metadata(ProviderMetadata {
                issuer: "http://issuer.example".to_owned(),
                ..metadata()
            }),
            Err(OidcError::InvalidIssuer)
        ));
        let client = OidcClient::from_metadata(metadata()).expect("metadata");
        assert!(matches!(
            client.authorization("console", "http://console.example/callback", &["openid"]),
            Err(OidcError::InvalidRedirect)
        ));
    }

    #[test]
    fn rejects_missing_openid_scope() {
        let client = OidcClient::from_metadata(metadata()).expect("metadata");
        assert!(matches!(
            client.authorization("console", "https://console.example/callback", &["profile"]),
            Err(OidcError::InvalidScopes)
        ));
    }

    #[test]
    fn authentication_modes_construct_with_validated_value_objects() {
        let direct = AuthConfig::direct_oidc(
            "https://issuer.example",
            "console",
            "https://console.example/auth/callback",
            None,
            ["openid", "profile"],
        )
        .expect("direct config");
        assert_eq!(direct.mode(), AuthMode::DirectOidc);
        assert_eq!(
            direct.as_direct_oidc().expect("direct mode").client_id().as_str(),
            "console"
        );

        let proxy = AuthConfig::trusted_proxy(
            "https://issuer.example",
            "console",
            "X-Forwarded-Access-Token",
            ["10.0.0.0/8"],
        )
        .expect("proxy config");
        assert_eq!(proxy.mode(), AuthMode::TrustedProxy);
        assert!(proxy.trusts_proxy_peer("10.1.2.3".parse().expect("peer")));
        assert!(!proxy.trusts_proxy_peer("192.0.2.1".parse().expect("peer")));

        let jwt = AuthConfig::jwt_only("https://issuer.example", ["api"]).expect("JWT config");
        assert_eq!(jwt.mode(), AuthMode::JwtOnly);

        let restored: AuthConfig = serde_json::from_value(serde_json::to_value(&proxy).expect("serialize config"))
            .expect("deserialize config");
        assert_eq!(restored, proxy);
    }

    #[test]
    fn authentication_modes_reject_invalid_values_at_construction_and_deserialization() {
        assert!(matches!(
            AuthConfig::trusted_proxy("https://issuer.example", "console", "X-User", ["10.0.0.0/8"]),
            Err(AuthConfigError::InvalidTokenHeader)
        ));
        assert!(matches!(
            AuthConfig::jwt_only("https://issuer.example", std::iter::empty::<&str>()),
            Err(AuthConfigError::InvalidAudience)
        ));
        assert!(serde_json::from_str::<AuthConfig>(
            r#"{"mode":"trusted_proxy","issuer":"https://issuer.example","audience":"console","token_header":"X-User","trusted_proxy_networks":["10.0.0.0/8"]}"#
        )
        .is_err());
    }

    #[test]
    fn authentication_config_deserialization_preserves_defaults() {
        let direct: AuthConfig = serde_json::from_str(
            r#"{"mode":"direct_oidc","issuer":"https://issuer.example","client_id":"console","redirect_uri":"https://console.example/auth/callback"}"#,
        )
        .expect("direct config");
        assert_eq!(
            direct.as_direct_oidc().expect("direct mode").scopes().as_slice(),
            ["openid"]
        );

        let proxy: AuthConfig = serde_json::from_str(
            r#"{"mode":"trusted_proxy","issuer":"https://issuer.example","audience":"console","trusted_proxy_networks":["10.0.0.0/8"]}"#,
        )
        .expect("proxy config");
        assert_eq!(proxy.token_header(), Some("X-Forwarded-Access-Token"));
    }

    #[test]
    fn value_objects_support_standard_conversion_traits() {
        let issuer = Issuer::try_from("https://issuer.example").expect("issuer");
        let issuer_url: Url = issuer.clone().into();
        assert_eq!(issuer_url.as_str(), issuer.as_str());
        assert_eq!("https://issuer.example".parse::<Issuer>().expect("issuer"), issuer);

        let client_id = ClientId::try_from("console").expect("client ID");
        let client_id_string: String = client_id.clone().into();
        assert_eq!(client_id_string, client_id.as_str());

        let token_header = "Authorization".parse::<TokenHeader>().expect("token header");
        assert_eq!(token_header.as_str(), "Authorization");

        let scopes: ScopeSet = vec!["openid".to_owned(), "profile".to_owned()]
            .try_into()
            .expect("scopes");
        assert_eq!(scopes.as_slice(), ["openid", "profile"]);

        let config: AuthConfig = DirectOidcConfig::try_new(
            issuer,
            client_id,
            "https://console.example/auth/callback",
            None,
            scopes.as_slice(),
        )
        .expect("direct config")
        .into();
        assert_eq!(config.mode(), AuthMode::DirectOidc);
    }

    #[test]
    fn discovery_preserves_an_issuer_path() {
        assert_eq!(
            discovery_url(&Url::parse("https://issuer.example/tenant").expect("issuer"))
                .expect("discovery")
                .as_str(),
            "https://issuer.example/tenant/.well-known/openid-configuration"
        );
        assert_eq!(
            discovery_url(&Url::parse("https://issuer.example").expect("issuer"))
                .expect("discovery")
                .as_str(),
            "https://issuer.example/.well-known/openid-configuration"
        );
    }

    #[test]
    fn accepts_loopback_ipv6_redirects() {
        assert!(validate_redirect_uri("http://[::1]:8080/callback").is_ok());
    }

    #[test]
    fn rejects_duplicate_id_token_claims_before_typed_deserialization() {
        let raw: Box<RawValue> =
            serde_json::from_str(r#"{"iss":"https://issuer.example","iss":"https://issuer.example","sub":"user"}"#)
                .expect("raw JSON");
        assert!(matches!(parse_id_token_claims(&raw), Err(OidcError::InvalidIdToken)));
    }

    #[test]
    fn verifies_a_signed_id_token_and_its_nonce_and_audience() {
        let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate key");
        let signing_key = EncodingKey::from_ec_der(&pair.serialize_der());
        let mut public_key = Jwk::from_encoding_key(&signing_key, Algorithm::ES256).expect("public key");
        public_key.common.key_id = Some("signing-key".to_owned());
        let mut header = Header::new(Algorithm::ES256);
        header.typ = Some("JWT".to_owned());
        header.kid = Some("signing-key".to_owned());
        let token = encode(
            &header,
            &json!({
                "iss": "https://issuer.example",
                "sub": "user-42",
                "aud": "console",
                "exp": jsonwebtoken::get_current_timestamp() + 300,
                "iat": jsonwebtoken::get_current_timestamp(),
                "nonce": "request-nonce"
            }),
            &signing_key,
        )
        .expect("sign token");
        let client = OidcClient::from_metadata(metadata()).expect("metadata");
        let verified = client
            .verify_id_token_with_jwks(&token, "console", "request-nonce", &JwkSet { keys: vec![public_key] })
            .expect("verify token");
        assert_eq!(verified.subject, "user-42");
    }
}
