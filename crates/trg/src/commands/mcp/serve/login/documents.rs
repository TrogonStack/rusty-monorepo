//! The JSON the OAuth endpoints answer with.

use serde::Serialize;

/// RFC 9728.
#[derive(Serialize)]
pub(super) struct ResourceMetadata<'a> {
    pub(super) resource: &'a str,
    pub(super) authorization_servers: [&'a str; 1],
    pub(super) bearer_methods_supported: [&'static str; 1],
}

/// RFC 8414.
#[derive(Serialize)]
pub(super) struct ServerMetadata<'a> {
    pub(super) issuer: &'a str,
    pub(super) authorization_endpoint: &'a str,
    pub(super) token_endpoint: &'a str,
    pub(super) registration_endpoint: &'a str,
    pub(super) response_types_supported: [&'static str; 1],
    pub(super) grant_types_supported: [&'static str; 1],
    pub(super) code_challenge_methods_supported: [&'static str; 1],
    pub(super) token_endpoint_auth_methods_supported: [&'static str; 1],
    pub(super) authorization_response_iss_parameter_supported: bool,
}

/// RFC 7591.
#[derive(Serialize)]
pub(super) struct Registration<'a> {
    pub(super) client_id: &'a str,
    pub(super) redirect_uris: Vec<&'a str>,
    pub(super) grant_types: [&'static str; 1],
    pub(super) response_types: [&'static str; 1],
    pub(super) token_endpoint_auth_method: &'static str,
}

#[derive(Serialize)]
pub(super) struct IssuedToken {
    pub(super) access_token: String,
    pub(super) token_type: &'static str,
}

#[derive(Serialize)]
pub(super) struct Refusal<'a> {
    pub(super) error: &'a str,
}
