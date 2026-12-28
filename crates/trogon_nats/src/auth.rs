use secrecy::SecretString;

use crate::constants::{ENV_NATS_TOKEN, ENV_NATS_USER};
use crate::credential_value::CredentialValue;
use crate::identity::NatsIdentity;
use crate::token::NatsToken;

mod config;

pub use config::NatsConfig;

/// NATS authentication: one identity, plus a token that may accompany any of
/// them or stand alone. There is at most one token, so two tokens cannot be
/// represented.
#[derive(Debug, Clone, Default)]
pub struct NatsAuth {
    pub identity: NatsIdentity,
    pub token: Option<NatsToken>,
}

impl NatsAuth {
    /// No identity and no token.
    pub fn none() -> Self {
        Self::default()
    }

    /// A token by itself. Give a caller's token as
    /// [`CredentialValue::Literal`] so it is never read as a reference.
    pub fn token(value: CredentialValue) -> Self {
        Self::none().with_token(value)
    }

    /// Adds `value` as the token sent with the identity.
    pub fn with_token(mut self, value: CredentialValue) -> Self {
        self.token = Some(NatsToken {
            value,
            setting: ENV_NATS_TOKEN,
        });
        self
    }

    pub fn is_none(&self) -> bool {
        matches!(self.identity, NatsIdentity::None) && self.token.is_none()
    }

    /// A short name for logs and spans. It never contains a secret.
    pub fn description(&self) -> String {
        match (&self.identity, &self.token) {
            (NatsIdentity::None, None) => "none".to_owned(),
            (NatsIdentity::None, Some(_)) => "token".to_owned(),
            (identity, None) => identity.description().to_owned(),
            (identity, Some(_)) => format!("{} and token", identity.description()),
        }
    }
}

impl From<NatsIdentity> for NatsAuth {
    fn from(identity: NatsIdentity) -> Self {
        Self { identity, token: None }
    }
}

/// A user and password become [`NatsIdentity::UserPassword`]; a user alone is a
/// token, as the `nats` CLI reads `NATS_USER`. An empty user or password counts
/// as unset. Both are percent-decoded and kept as literals, never as references.
fn auth_from_userinfo(userinfo: &str) -> Option<NatsAuth> {
    let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
    if user.is_empty() {
        return None;
    }
    Some(if password.is_empty() {
        NatsAuth {
            identity: NatsIdentity::None,
            token: Some(NatsToken {
                value: CredentialValue::Literal(SecretString::from(user)),
                setting: ENV_NATS_USER,
            }),
        }
    } else {
        NatsAuth::from(NatsIdentity::UserPassword {
            user: user.to_owned(),
            password: CredentialValue::Literal(SecretString::from(password)),
        })
    })
}
