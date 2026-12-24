use std::fmt;

use reqwest::RequestBuilder;
use url::form_urlencoded::byte_serialize;

use crate::OidcError;

/// A non-empty OAuth client secret, redacted from `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub struct ClientSecret(String);

impl ClientSecret {
    /// Construct a non-empty client secret.
    pub fn try_new(value: impl Into<String>) -> Result<Self, OidcError> {
        let value = value.into();
        if value.is_empty() {
            return Err(OidcError::InvalidClientSecret);
        }
        Ok(Self(value))
    }
}

impl TryFrom<&str> for ClientSecret {
    type Error = OidcError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for ClientSecret {
    type Error = OidcError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl fmt::Debug for ClientSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ClientSecret([REDACTED])")
    }
}

/// How the client authenticates to the token endpoint.
///
/// This must match the method the client is registered for. Providers that do
/// not record one default to `client_secret_basic`, which is what converting
/// from an optional secret selects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientAuthentication {
    /// A public client identified only by its client ID (`none`).
    Public,
    /// The secret is sent with HTTP Basic authentication (`client_secret_basic`).
    ClientSecretBasic(ClientSecret),
    /// The secret is sent in the request body (`client_secret_post`).
    ClientSecretPost(ClientSecret),
}

impl From<Option<ClientSecret>> for ClientAuthentication {
    fn from(secret: Option<ClientSecret>) -> Self {
        secret.map_or(Self::Public, Self::ClientSecretBasic)
    }
}

impl ClientAuthentication {
    pub(crate) fn apply<'a>(
        &'a self,
        request: RequestBuilder,
        form: &mut Vec<(&'static str, &'a str)>,
        client_id: &'a str,
    ) -> RequestBuilder {
        match self {
            Self::Public => {
                form.push(("client_id", client_id));
                request
            }
            // RFC 6749 section 2.3.1 form-encodes both values before Basic encoding.
            Self::ClientSecretBasic(secret) => request.basic_auth(form_encode(client_id), Some(form_encode(&secret.0))),
            Self::ClientSecretPost(secret) => {
                form.push(("client_id", client_id));
                form.push(("client_secret", &secret.0));
                request
            }
        }
    }
}

fn form_encode(value: &str) -> String {
    byte_serialize(value.as_bytes()).collect()
}
