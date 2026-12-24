use reqwest::RequestBuilder;
use secrecy::{ExposeSecret, SecretString};
use url::form_urlencoded::byte_serialize;

use crate::OidcError;

/// A non-empty OAuth client secret.
#[derive(Clone, Debug)]
pub struct ClientSecret(SecretString);

impl ClientSecret {
    /// Construct a non-empty client secret.
    pub fn try_new(value: impl Into<SecretString>) -> Result<Self, OidcError> {
        let value = value.into();
        if value.expose_secret().is_empty() {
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

impl TryFrom<SecretString> for ClientSecret {
    type Error = OidcError;

    fn try_from(value: SecretString) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl TryFrom<String> for ClientSecret {
    type Error = OidcError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

/// How the client authenticates to the token endpoint.
///
/// This must match the method the client is registered for. Providers that do
/// not record one default to `client_secret_basic`, which is what converting
/// from an optional secret selects.
#[derive(Clone, Debug)]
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
            Self::ClientSecretBasic(secret) => {
                request.basic_auth(form_encode(client_id), Some(form_encode(secret.0.expose_secret())))
            }
            Self::ClientSecretPost(secret) => {
                form.push(("client_id", client_id));
                form.push(("client_secret", secret.0.expose_secret()));
                request
            }
        }
    }
}

fn form_encode(value: &str) -> String {
    byte_serialize(value.as_bytes()).collect()
}
