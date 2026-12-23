use secrecy::SecretString;

use crate::auth_misconfiguration::AuthMisconfiguration;
use crate::constants::{ENV_NATS_TOKEN, ENV_NATS_USER};
use crate::credential_value::CredentialValue;
use crate::identity::NatsIdentity;
use crate::tls::{NatsTls, TlsMisconfiguration};
use crate::token::NatsToken;
use crate::unsupported::UnsupportedVariable;
use crate::url::{decode, strip_userinfo, ConflictingUrlCredentials, NatsUrl};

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

/// Everything needed to connect. `auth`, `tls`, `url_credentials` and
/// `unsupported` keep a misconfiguration as it was read, so
/// [`connect`](crate::connect()), [`connect_once`](crate::connect_once()) and
/// [`connect_options`](crate::connect_options()) report it instead of
/// connecting some other way.
#[derive(Debug, Clone)]
pub struct NatsConfig {
    /// Server addresses. Constructors strip `user:password@` userinfo from
    /// them, because async-nats would ignore it.
    pub servers: Vec<String>,
    pub auth: Result<NatsAuth, AuthMisconfiguration>,
    pub tls: Result<NatsTls, TlsMisconfiguration>,
    /// An error when `auth` came from server URLs that carry different userinfo.
    pub url_credentials: Result<(), ConflictingUrlCredentials>,
    /// An error when a variable this crate cannot honor was set.
    pub unsupported: Result<(), UnsupportedVariable>,
}

impl NatsConfig {
    /// Builds a config from `servers` and `auth`. Userinfo in a server URL
    /// (`nats://user:pass@host`, `nats://token@host`) is removed from the
    /// address and used as authentication only when `auth` is
    /// [`NatsAuth::none`]; an explicit `auth` always wins.
    pub fn new(servers: Vec<String>, auth: NatsAuth) -> Self {
        Self::resolved(servers, Ok(auth))
    }

    /// Like [`new`](Self::new), but a failed `auth` is kept as the error and
    /// never replaced by URL userinfo.
    pub(crate) fn resolved(servers: Vec<String>, auth: Result<NatsAuth, AuthMisconfiguration>) -> Self {
        let (servers, from_url) = strip_userinfo(servers);
        let (auth, url_credentials) = match (auth, from_url) {
            (Ok(auth), Ok(Some(userinfo))) if auth.is_none() => {
                (Ok(auth_from_userinfo(&userinfo).unwrap_or(auth)), Ok(()))
            }
            (Ok(auth), Err(conflict)) if auth.is_none() => (Ok(auth), Err(conflict)),
            (auth, _) => (auth, Ok(())),
        };
        Self {
            servers,
            auth,
            tls: Ok(NatsTls::default()),
            url_credentials,
            unsupported: Ok(()),
        }
    }

    /// Builds a config from a validated NATS server URL.
    pub fn from_url(url: impl Into<NatsUrl>) -> Self {
        let url = url.into();
        Self::new(vec![url.as_str().to_owned()], NatsAuth::none())
    }

    pub fn with_tls(mut self, tls: NatsTls) -> Self {
        self.tls = Ok(tls);
        self
    }

    /// A short name for logs and spans, never containing a secret.
    pub fn auth_description(&self) -> String {
        self.auth
            .as_ref()
            .map_or_else(|_| "invalid".to_owned(), NatsAuth::description)
    }
}

/// A user and password become [`NatsIdentity::UserPassword`]; a user alone is a
/// token, as the `nats` CLI reads `NATS_USER`. An empty user or password counts
/// as unset. Both are percent-decoded and kept as literals, never as references.
fn auth_from_userinfo(userinfo: &str) -> Option<NatsAuth> {
    let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
    let user = decode(user);
    if user.is_empty() {
        return None;
    }
    let password = decode(password);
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
            user,
            password: CredentialValue::Literal(SecretString::from(password)),
        })
    })
}
