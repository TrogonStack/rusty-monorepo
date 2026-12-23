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
use serde::Deserialize;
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
/// The modes are mutually exclusive. Direct OIDC is the browser authorization
/// code flow. Trusted proxy accepts a proxy-forwarded, application-verified
/// bearer token only from a configured network boundary. JWT-only exposes no
/// browser login and verifies bearer tokens directly at the API boundary.
#[derive(Clone, Debug, Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AuthConfig {
    /// Browser sign-in through an OIDC authorization server.
    DirectOidc {
        /// OIDC issuer used for discovery and ID-token validation.
        issuer: String,
        /// Registered OIDC client identifier.
        client_id: String,
        /// Exact HTTPS callback URI registered for the client.
        redirect_uri: String,
        /// Optional file containing a confidential client secret.
        #[serde(default)]
        client_secret_file: Option<String>,
        /// Scopes requested by the browser flow.
        #[serde(default = "default_scopes")]
        scopes: Vec<String>,
    },
    /// A trusted reverse proxy forwards a bearer token for verification.
    TrustedProxy {
        /// Issuer used to verify the proxy-forwarded token.
        issuer: String,
        /// Audience required on the proxy-forwarded token.
        audience: String,
        /// Header carrying the bearer token. Only explicit token headers are accepted.
        #[serde(default = "default_token_header")]
        token_header: String,
        /// Source networks allowed to submit the proxy-forwarded token.
        trusted_proxy_networks: Vec<String>,
    },
    /// API bearer authentication with no browser login surface.
    JwtOnly {
        /// Issuer used to verify API bearer tokens.
        issuer: String,
        /// Accepted token audiences.
        audiences: Vec<String>,
    },
}

impl AuthConfig {
    /// Validate the selected authentication boundary and its mode-specific fields.
    pub fn validate(&self) -> Result<(), AuthConfigError> {
        match self {
            Self::DirectOidc {
                issuer,
                client_id,
                redirect_uri,
                client_secret_file,
                scopes,
            } => {
                validate_issuer(issuer).map_err(|_| AuthConfigError::InvalidIssuer)?;
                validate_redirect_uri(redirect_uri).map_err(|_| AuthConfigError::InvalidRedirectUri)?;
                if client_id.trim().is_empty()
                    || scopes.is_empty()
                    || !scopes.iter().any(|scope| scope == "openid")
                    || scopes
                        .iter()
                        .any(|scope| scope.is_empty() || scope.contains(char::is_whitespace))
                    || client_secret_file.as_deref().is_some_and(|path| path.trim().is_empty())
                {
                    return Err(AuthConfigError::InvalidDirectOidc);
                }
            }
            Self::TrustedProxy {
                issuer,
                audience,
                token_header,
                trusted_proxy_networks,
            } => {
                validate_issuer(issuer).map_err(|_| AuthConfigError::InvalidIssuer)?;
                if audience.trim().is_empty()
                    || !matches!(token_header.as_str(), "Authorization" | "X-Forwarded-Access-Token")
                    || trusted_proxy_networks.is_empty()
                    || trusted_proxy_networks
                        .iter()
                        .any(|network| IpNet::from_str(network).is_err())
                {
                    return Err(AuthConfigError::InvalidTrustedProxy);
                }
            }
            Self::JwtOnly { issuer, audiences } => {
                validate_issuer(issuer).map_err(|_| AuthConfigError::InvalidIssuer)?;
                if audiences.is_empty() || audiences.iter().any(|audience| audience.trim().is_empty()) {
                    return Err(AuthConfigError::InvalidJwtOnly);
                }
            }
        }
        Ok(())
    }

    /// Return true when a request source is inside the configured proxy boundary.
    pub fn trusts_proxy_peer(&self, peer: IpAddr) -> bool {
        match self {
            Self::TrustedProxy {
                trusted_proxy_networks, ..
            } => trusted_proxy_networks
                .iter()
                .filter_map(|network| IpNet::from_str(network).ok())
                .any(|network| network.contains(&peer)),
            _ => false,
        }
    }

    /// Return the bearer header configured for a trusted proxy deployment.
    pub fn token_header(&self) -> Option<&str> {
        match self {
            Self::TrustedProxy { token_header, .. } => Some(token_header),
            _ => None,
        }
    }
}

/// Errors returned when an authentication boundary is incomplete or ambiguous.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AuthConfigError {
    /// The issuer must satisfy the HTTPS OIDC issuer rules.
    #[error("authentication issuer is invalid")]
    InvalidIssuer,
    /// The direct browser callback must satisfy the redirect URI rules.
    #[error("direct OIDC redirect URI is invalid")]
    InvalidRedirectUri,
    /// Direct OIDC is missing a required browser-flow field.
    #[error("direct OIDC configuration is invalid")]
    InvalidDirectOidc,
    /// Trusted proxy configuration has an invalid boundary or token header.
    #[error("trusted proxy configuration is invalid")]
    InvalidTrustedProxy,
    /// JWT-only configuration has no usable audience.
    #[error("JWT-only configuration is invalid")]
    InvalidJwtOnly,
}

fn default_scopes() -> Vec<String> {
    vec!["openid".to_owned()]
}

fn default_token_header() -> String {
    "X-Forwarded-Access-Token".to_owned()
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
            || !scopes.iter().any(|scope| *scope == "openid")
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
    let url = Url::parse(value).map_err(|_| OidcError::InvalidRedirect)?;
    let loopback = url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (url.scheme() != "https" && !loopback)
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(OidcError::InvalidRedirect);
    }
    Ok(())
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
    fn authentication_modes_validate_without_ambiguous_fields() {
        let direct = AuthConfig::DirectOidc {
            issuer: "https://issuer.example".to_owned(),
            client_id: "console".to_owned(),
            redirect_uri: "https://console.example/auth/callback".to_owned(),
            client_secret_file: None,
            scopes: vec!["openid".to_owned(), "profile".to_owned()],
        };
        assert!(direct.validate().is_ok());

        let proxy = AuthConfig::TrustedProxy {
            issuer: "https://issuer.example".to_owned(),
            audience: "console".to_owned(),
            token_header: "X-Forwarded-Access-Token".to_owned(),
            trusted_proxy_networks: vec!["10.0.0.0/8".to_owned()],
        };
        assert!(proxy.validate().is_ok());
        assert!(proxy.trusts_proxy_peer("10.1.2.3".parse().expect("peer")));
        assert!(!proxy.trusts_proxy_peer("192.0.2.1".parse().expect("peer")));

        let jwt = AuthConfig::JwtOnly {
            issuer: "https://issuer.example".to_owned(),
            audiences: vec!["api".to_owned()],
        };
        assert!(jwt.validate().is_ok());
    }

    #[test]
    fn authentication_modes_reject_unsafe_proxy_headers_and_empty_audiences() {
        let proxy = AuthConfig::TrustedProxy {
            issuer: "https://issuer.example".to_owned(),
            audience: "console".to_owned(),
            token_header: "X-User".to_owned(),
            trusted_proxy_networks: vec!["10.0.0.0/8".to_owned()],
        };
        assert!(matches!(proxy.validate(), Err(AuthConfigError::InvalidTrustedProxy)));

        let jwt = AuthConfig::JwtOnly {
            issuer: "https://issuer.example".to_owned(),
            audiences: vec![],
        };
        assert!(matches!(jwt.validate(), Err(AuthConfigError::InvalidJwtOnly)));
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
