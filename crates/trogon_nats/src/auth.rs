use std::fmt;

use crate::credential_value::{CredentialValue, Location, NKeySeed};
use crate::tls::{NatsTls, TlsMisconfiguration};
use crate::url::{strip_userinfo, ConflictingUrlCredentials};

/// NATS authentication method, chosen exclusively; see
/// [`NatsSettings`](crate::settings::NatsSettings) for the precedence.
///
/// `Credentials`, `NKey`, and `Jwt` need the `nkeys` crate feature to connect.
/// Without it they still resolve from settings the same way, and connecting
/// fails with [`SettingError::FeatureDisabled`](crate::SettingError::FeatureDisabled).
#[derive(Clone)]
pub enum NatsAuth {
    Credentials(Location),
    NKey(NKeySeed),
    UserPassword {
        user: String,
        password: CredentialValue,
    },
    Jwt {
        jwt: CredentialValue,
        seed: Option<CredentialValue>,
    },
    Token(CredentialValue),
    None,
}

/// Secret-bearing values are redacted by their own `Debug`.
impl fmt::Debug for NatsAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Credentials(location) => f.debug_tuple("Credentials").field(location).finish(),
            Self::NKey(location) => f.debug_tuple("NKey").field(location).finish(),
            Self::UserPassword { user, password } => f
                .debug_struct("UserPassword")
                .field("user", user)
                .field("password", password)
                .finish(),
            Self::Jwt { jwt, seed } => f.debug_struct("Jwt").field("jwt", jwt).field("seed", seed).finish(),
            Self::Token(token) => f.debug_tuple("Token").field(token).finish(),
            Self::None => f.write_str("None"),
        }
    }
}

impl NatsAuth {
    /// A short name for logs and spans. It never contains a secret.
    pub fn description(&self) -> &'static str {
        match self {
            Self::Credentials(_) => "credentials file",
            Self::NKey(_) => "NKey",
            Self::UserPassword { .. } => "user/password",
            Self::Jwt { seed: Some(_), .. } => "JWT",
            Self::Jwt { seed: None, .. } => "JWT without signature",
            Self::Token(_) => "token",
            Self::None => "none",
        }
    }
}

/// Everything needed to connect. `tls` and `url_credentials` keep a
/// misconfiguration as it was read, so [`connect`](crate::connect()),
/// [`connect_once`](crate::connect_once()) and
/// [`connect_options`](crate::connect_options()) report it instead of
/// connecting some other way.
#[derive(Debug, Clone)]
pub struct NatsConfig {
    /// Server addresses. Constructors strip `user:password@` userinfo from
    /// them, because async-nats would ignore it.
    pub servers: Vec<String>,
    pub auth: NatsAuth,
    pub tls: Result<NatsTls, TlsMisconfiguration>,
    /// An error when `auth` came from server URLs that carry different userinfo.
    pub url_credentials: Result<(), ConflictingUrlCredentials>,
}

impl NatsConfig {
    /// Builds a config from `servers` and `auth`. Userinfo in a server URL
    /// (`nats://user:pass@host`, `nats://token@host`) is removed from the
    /// address and used as authentication only when `auth` is
    /// [`NatsAuth::None`]; an explicit `auth` always wins.
    pub fn new(servers: Vec<String>, auth: NatsAuth) -> Self {
        let (servers, from_url) = strip_userinfo(servers);
        let (auth, url_credentials) = match (auth, from_url) {
            (NatsAuth::None, Ok(Some(url_auth))) => (url_auth, Ok(())),
            (NatsAuth::None, Err(conflict)) => (NatsAuth::None, Err(conflict)),
            (auth, _) => (auth, Ok(())),
        };
        Self {
            servers,
            auth,
            tls: Ok(NatsTls::default()),
            url_credentials,
        }
    }

    pub fn from_url(url: impl Into<String>) -> Self {
        Self::new(vec![url.into()], NatsAuth::None)
    }

    pub fn with_tls(mut self, tls: NatsTls) -> Self {
        self.tls = Ok(tls);
        self
    }
}

#[cfg(test)]
mod tests;
