use super::{auth_from_userinfo, NatsAuth};
use crate::auth_misconfiguration::AuthMisconfiguration;
use crate::tls::{NatsTls, TlsMisconfiguration};
use crate::unsupported::UnsupportedVariable;
use crate::url::{strip_userinfo, ConflictingUrlCredentials, NatsServer, NatsUrl};
use crate::ReconnectPolicy;

/// Everything needed to connect. `auth`, `tls`, `url_credentials_error` and
/// `unsupported_error` keep a misconfiguration as it was read, so
/// [`connect`](crate::connect()), [`connect_once`](crate::connect_once()) and
/// [`connect_options`](crate::connect_options()) report it instead of
/// connecting some other way.
#[derive(Debug, Clone)]
pub struct NatsConfig {
    /// Server addresses. Constructors strip `user:password@` userinfo from
    /// them, because async-nats would ignore it.
    pub servers: Vec<NatsServer>,
    pub auth: Result<NatsAuth, AuthMisconfiguration>,
    pub tls: Result<NatsTls, TlsMisconfiguration>,
    pub reconnect_policy: ReconnectPolicy,
    /// Present when server URLs carry different userinfo values.
    pub url_credentials_error: Option<ConflictingUrlCredentials>,
    /// Present when a variable this crate cannot honor was set.
    pub unsupported_error: Option<UnsupportedVariable>,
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
        let (auth, url_credentials_error) = match (auth, from_url) {
            (Ok(auth), Ok(Some(userinfo))) if auth.is_none() => {
                (Ok(auth_from_userinfo(userinfo).unwrap_or(auth)), None)
            }
            (Ok(auth), Err(conflict)) if auth.is_none() => (Ok(auth), Some(conflict)),
            (auth, _) => (auth, None),
        };
        Self {
            servers,
            auth,
            tls: Ok(NatsTls::default()),
            reconnect_policy: ReconnectPolicy::default(),
            url_credentials_error,
            unsupported_error: None,
        }
    }

    /// Builds a config from a validated NATS server URL.
    pub fn from_url(url: impl Into<NatsUrl>) -> Self {
        let url = url.into();
        Self::new(vec![url.as_ref().to_owned()], NatsAuth::none())
    }

    pub fn with_tls(mut self, tls: NatsTls) -> Self {
        self.tls = Ok(tls);
        self
    }

    pub fn with_reconnect_policy(mut self, reconnect_policy: ReconnectPolicy) -> Self {
        self.reconnect_policy = reconnect_policy;
        self
    }

    /// A short name for logs and spans, never containing a secret.
    pub fn auth_description(&self) -> String {
        self.auth
            .as_ref()
            .map_or_else(|_| "invalid".to_owned(), NatsAuth::description)
    }
}
