use secrecy::{ExposeSecret, SecretString};

use crate::auth::{NatsAuth, NatsConfig};
use crate::auth_misconfiguration::AuthMisconfiguration;
use crate::connect::redact_server_userinfo;
use crate::constants::{
    DEFAULT_NATS_URL, ENV_NATS_CA, ENV_NATS_CERT, ENV_NATS_CONTEXT, ENV_NATS_CREDS, ENV_NATS_JWT, ENV_NATS_KEY,
    ENV_NATS_NKEY, ENV_NATS_PASSWORD, ENV_NATS_SEED, ENV_NATS_SOCKS_PROXY, ENV_NATS_TLS_DISABLED, ENV_NATS_TOKEN,
    ENV_NATS_URL, ENV_NATS_USER, TLS_DISABLED_VALUES,
};
use crate::credential_value::{CredentialValue, Location};
use crate::identity::NatsIdentity;
use crate::tls::{ClientCertificate, IncompleteClientCertificate, NatsTls, TlsMisconfiguration};
use crate::token::NatsToken;
use crate::unsupported::UnsupportedVariable;
use trogon_std::env::ReadEnv;

/// Raw, unparsed connection inputs. Every source (environment, CLI flags,
/// config files) fills this in, and [`resolve`](Self::resolve) is the single
/// place that decides which authentication method wins.
///
/// This implements the resolver of NATS ADR-64 (NATS Client Connection
/// Environment Variables). [`from_env`](Self::from_env) is the explicit opt-in
/// step, and values an application sets on a field itself are used as given,
/// ahead of anything read from the environment.
///
/// One identity is selected, the first present of:
/// 1. `user` with `password`, or `user` alone as a token
/// 2. `creds`
/// 3. `nkey` (a seed file location, never an inline seed)
/// 4. `jwt` with `seed`
/// 5. `jwt` alone, as a bearer JWT
///
/// `token` accompanies whichever identity is selected, or is used by itself
/// when there is none. `user` alone is already a token, so `token` next to it
/// is two tokens and an error. `seed` without `jwt` is an error, and a
/// malformed selected identity never falls back to another one. Userinfo in
/// the server URLs (`user:password@host` or `token@host`) is the last resort,
/// used only when nothing above is set.
///
/// `context` and `socks_proxy` (`NATS_CONTEXT`, `NATS_SOCKS_PROXY`) are not
/// supported, so setting either is an error.
///
/// TLS is always on, which extends the ADR. Only `NATS_TLS_DISABLED` turns it
/// off, and [`resolve`](Self::resolve) reads that variable from the environment
/// it is given rather than from a field, so no CLI flag or config file can
/// disable TLS.
///
/// Empty values count as unset. Errors name the variable and never its value.
#[derive(Clone, Default)]
pub struct NatsSettings {
    pub url: Option<String>,
    pub user: Option<SecretString>,
    pub password: Option<SecretString>,
    pub token: Option<SecretString>,
    pub creds: Option<SecretString>,
    /// An NKey seed file location.
    pub nkey: Option<SecretString>,
    pub jwt: Option<SecretString>,
    pub seed: Option<SecretString>,
    pub cert: Option<String>,
    pub key: Option<String>,
    pub ca: Option<String>,
    /// Unsupported: setting it makes resolution fail when connecting.
    pub context: Option<String>,
    /// Unsupported: setting it makes resolution fail when connecting.
    pub socks_proxy: Option<String>,
}

/// `url` can carry userinfo and `user` alone is used as a token, so both are
/// redacted along with the secret fields.
impl std::fmt::Debug for NatsSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let redacted = |set: bool| set.then_some("[REDACTED]");
        f.debug_struct("NatsSettings")
            .field(
                "url",
                &self
                    .url
                    .as_deref()
                    .map(|url| url.split(',').map(redact_server_userinfo).collect::<Vec<_>>().join(",")),
            )
            .field("user", &self.user)
            .field("password", &self.password)
            .field("token", &self.token)
            .field("creds", &self.creds)
            .field("nkey", &self.nkey)
            .field("jwt", &self.jwt)
            .field("seed", &self.seed)
            .field("cert", &self.cert)
            .field("key", &self.key)
            .field("ca", &self.ca)
            .field("context", &self.context)
            .field("socks_proxy", &redacted(self.socks_proxy.is_some()))
            .finish()
    }
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

fn secret(value: &Option<SecretString>) -> Option<&str> {
    value
        .as_ref()
        .map(|value| value.expose_secret())
        .filter(|value| !value.is_empty())
}

fn location(value: &Option<String>) -> Option<Location> {
    non_empty(value).and_then(Location::parse)
}

fn secret_location(value: &Option<SecretString>) -> Option<Location> {
    secret(value).and_then(Location::parse)
}

impl NatsSettings {
    /// Reads the `nats` CLI variables (`NATS_URL`, `NATS_CREDS`, ...). Unset and
    /// empty variables are left as `None`.
    pub fn from_env(env: &impl ReadEnv) -> Self {
        let read = |name: &str| env.var(name).ok();
        let read_secret = |name: &str| read(name).filter(|value| !value.is_empty()).map(SecretString::from);
        Self {
            url: read(ENV_NATS_URL),
            user: read_secret(ENV_NATS_USER),
            password: read_secret(ENV_NATS_PASSWORD),
            token: read_secret(ENV_NATS_TOKEN),
            creds: read_secret(ENV_NATS_CREDS),
            nkey: read_secret(ENV_NATS_NKEY),
            jwt: read_secret(ENV_NATS_JWT),
            seed: read_secret(ENV_NATS_SEED),
            cert: read(ENV_NATS_CERT),
            key: read(ENV_NATS_KEY),
            ca: read(ENV_NATS_CA),
            context: read(ENV_NATS_CONTEXT),
            socks_proxy: read(ENV_NATS_SOCKS_PROXY),
        }
    }

    /// Decides authentication, servers and TLS. `env` is read only for
    /// `NATS_TLS_DISABLED`. A setting that cannot be honored is kept in the
    /// returned config, as for TLS, and reported when connecting.
    pub fn resolve(&self, env: &impl ReadEnv) -> NatsConfig {
        let mut config = NatsConfig::resolved(self.servers(), self.auth());
        config.tls = self.tls(env.var(ENV_NATS_TLS_DISABLED).ok());
        config.unsupported = self.unsupported();
        config
    }

    fn unsupported(&self) -> Result<(), UnsupportedVariable> {
        [
            (ENV_NATS_CONTEXT, non_empty(&self.context)),
            (ENV_NATS_SOCKS_PROXY, non_empty(&self.socks_proxy)),
        ]
        .into_iter()
        .find(|(_, value)| value.is_some())
        .map_or(Ok(()), |(name, _)| Err(UnsupportedVariable(name)))
    }

    fn auth(&self) -> Result<NatsAuth, AuthMisconfiguration> {
        let user = secret(&self.user);
        let password = secret(&self.password);
        let jwt = secret(&self.jwt);
        let seed = secret(&self.seed);
        let token = secret(&self.token).and_then(CredentialValue::parse);

        if seed.is_some() && jwt.is_none() {
            return Err(AuthMisconfiguration::SeedWithoutJwt);
        }
        if password.is_some() && user.is_none() {
            tracing::warn!(
                setting = ENV_NATS_PASSWORD,
                requires = ENV_NATS_USER,
                "setting is set without the one it needs, so it is ignored"
            );
        }

        let identity = if let Some(user) = user {
            match password.and_then(CredentialValue::parse) {
                Some(password) => NatsIdentity::UserPassword {
                    user: user.to_owned(),
                    password,
                },
                None => {
                    if token.is_some() {
                        return Err(AuthMisconfiguration::TwoTokens);
                    }
                    return Ok(NatsAuth {
                        identity: NatsIdentity::None,
                        token: CredentialValue::parse(user).map(|value| NatsToken {
                            value,
                            setting: ENV_NATS_USER,
                        }),
                    });
                }
            }
        } else if let Some(creds) = secret_location(&self.creds) {
            NatsIdentity::Credentials(creds)
        } else if let Some(nkey) = secret_location(&self.nkey) {
            NatsIdentity::NKey(nkey)
        } else if let Some(jwt) = jwt.and_then(CredentialValue::parse) {
            NatsIdentity::Jwt {
                jwt,
                seed: seed.and_then(CredentialValue::parse),
            }
        } else {
            NatsIdentity::None
        };
        Ok(NatsAuth {
            identity,
            token: token.map(|value| NatsToken {
                value,
                setting: ENV_NATS_TOKEN,
            }),
        })
    }

    fn tls(&self, disabled: Option<String>) -> Result<NatsTls, TlsMisconfiguration> {
        match disabled.filter(|value| !value.is_empty()) {
            None => Ok(NatsTls::Enabled {
                ca: location(&self.ca),
                client_cert: self
                    .client_cert()
                    .map_err(TlsMisconfiguration::IncompleteClientCertificate)?,
            }),
            Some(value)
                if TLS_DISABLED_VALUES
                    .iter()
                    .any(|accepted| value.eq_ignore_ascii_case(accepted)) =>
            {
                self.disabled_tls()
            }
            Some(value) => Err(TlsMisconfiguration::UnrecognizedDisabledValue(value)),
        }
    }

    fn disabled_tls(&self) -> Result<NatsTls, TlsMisconfiguration> {
        [
            (ENV_NATS_CA, &self.ca),
            (ENV_NATS_CERT, &self.cert),
            (ENV_NATS_KEY, &self.key),
        ]
        .into_iter()
        .find(|(_, value)| non_empty(value).is_some())
        .map_or(Ok(NatsTls::Disabled), |(setting, _)| {
            Err(TlsMisconfiguration::DisabledAlongside(setting))
        })
    }

    fn client_cert(&self) -> Result<Option<ClientCertificate>, IncompleteClientCertificate> {
        match (location(&self.cert), location(&self.key)) {
            (Some(cert), Some(key)) => Ok(Some(ClientCertificate { cert, key })),
            (Some(_), None) => Err(IncompleteClientCertificate::MissingKey),
            (None, Some(_)) => Err(IncompleteClientCertificate::MissingCert),
            (None, None) => Ok(None),
        }
    }

    fn servers(&self) -> Vec<String> {
        non_empty(&self.url)
            .unwrap_or(DEFAULT_NATS_URL)
            .split(',')
            .map(|server| server.trim().to_owned())
            .filter(|server| !server.is_empty())
            .collect()
    }
}

impl NatsConfig {
    /// Build config from the same environment variables the `nats` CLI reads,
    /// plus `NATS_TLS_DISABLED`. See [`NatsSettings`] for the precedence rules.
    pub fn from_env(env: &impl ReadEnv) -> Self {
        NatsSettings::from_env(env).resolve(env)
    }
}
