use secrecy::{ExposeSecret, SecretString};

use crate::auth::{NatsAuth, NatsConfig};
use crate::connect::redact_server_userinfo;
use crate::constants::{
    DEFAULT_NATS_URL, ENV_NATS_CA, ENV_NATS_CERT, ENV_NATS_CREDS, ENV_NATS_JWT, ENV_NATS_KEY, ENV_NATS_NKEY,
    ENV_NATS_PASSWORD, ENV_NATS_SEED, ENV_NATS_TLS_DISABLED, ENV_NATS_TOKEN, ENV_NATS_URL, ENV_NATS_USER,
    TLS_DISABLED_VALUES,
};
use crate::credential_value::{CredentialValue, Location, NKeySeed};
use crate::env::ReadEnv;
use crate::tls::{ClientCertificate, IncompleteClientCertificate, NatsTls, TlsMisconfiguration};

/// Raw, unparsed connection inputs. Every source (environment, CLI flags,
/// config files) fills this in, and [`resolve`](Self::resolve) is the single
/// place that decides which authentication method wins.
///
/// Values are read the way the `nats` CLI reads them, and the precedence is:
/// 1. `creds`
/// 2. `nkey`
/// 3. `user` + `password`
/// 4. `token`, or `user` when it is set without a `password`
/// 5. `jwt` (signed with `seed` when present)
/// 6. userinfo in the server URLs (`user:password@host` or `token@host`)
///
/// TLS is always on. Only `NATS_TLS_DISABLED` turns it off, and
/// [`resolve`](Self::resolve) reads that variable from the environment it is
/// given rather than from a field, so no CLI flag or config file can disable
/// TLS.
///
/// Empty values count as unset.
#[derive(Clone, Default)]
pub struct NatsSettings {
    pub url: Option<String>,
    pub user: Option<String>,
    pub password: Option<SecretString>,
    pub token: Option<SecretString>,
    pub creds: Option<String>,
    pub nkey: Option<SecretString>,
    pub jwt: Option<SecretString>,
    pub seed: Option<SecretString>,
    pub cert: Option<String>,
    pub key: Option<String>,
    pub ca: Option<String>,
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
            .field("user", &redacted(self.user.is_some()))
            .field("password", &redacted(self.password.is_some()))
            .field("token", &redacted(self.token.is_some()))
            .field("creds", &self.creds)
            .field("nkey", &redacted(self.nkey.is_some()))
            .field("jwt", &redacted(self.jwt.is_some()))
            .field("seed", &redacted(self.seed.is_some()))
            .field("cert", &self.cert)
            .field("key", &self.key)
            .field("ca", &self.ca)
            .finish()
    }
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

fn secret(value: &Option<SecretString>) -> Option<&str> {
    value.as_ref().map(|value| value.expose_secret())
}

fn location(value: &Option<String>) -> Option<Location> {
    non_empty(value).and_then(Location::parse)
}

impl NatsSettings {
    /// Reads the `nats` CLI variables (`NATS_URL`, `NATS_CREDS`, ...). Unset and
    /// empty variables are left as `None`.
    pub fn from_env(env: &impl ReadEnv) -> Self {
        let read = |name: &str| env.var(name).ok();
        let read_secret = |name: &str| read(name).filter(|value| !value.is_empty()).map(SecretString::from);
        Self {
            url: read(ENV_NATS_URL),
            user: read(ENV_NATS_USER),
            password: read_secret(ENV_NATS_PASSWORD),
            token: read_secret(ENV_NATS_TOKEN),
            creds: read(ENV_NATS_CREDS),
            nkey: read_secret(ENV_NATS_NKEY),
            jwt: read_secret(ENV_NATS_JWT),
            seed: read_secret(ENV_NATS_SEED),
            cert: read(ENV_NATS_CERT),
            key: read(ENV_NATS_KEY),
            ca: read(ENV_NATS_CA),
        }
    }

    /// Decides authentication, servers and TLS. `env` is read only for
    /// `NATS_TLS_DISABLED`.
    pub fn resolve(&self, env: &impl ReadEnv) -> NatsConfig {
        let user = non_empty(&self.user);
        let password = secret(&self.password);

        let auth = non_empty(&self.creds)
            .and_then(Location::parse)
            .map(NatsAuth::Credentials)
            .or_else(|| secret(&self.nkey).and_then(NKeySeed::parse).map(NatsAuth::NKey))
            .or_else(|| {
                user.zip(password).and_then(|(user, password)| {
                    CredentialValue::parse(password).map(|password| NatsAuth::UserPassword {
                        user: user.to_owned(),
                        password,
                    })
                })
            })
            .or_else(|| {
                secret(&self.token)
                    .or(user.filter(|_| password.is_none()))
                    .and_then(CredentialValue::parse)
                    .map(NatsAuth::Token)
            })
            .or_else(|| {
                secret(&self.jwt)
                    .and_then(CredentialValue::parse)
                    .map(|jwt| NatsAuth::Jwt {
                        jwt,
                        seed: secret(&self.seed).and_then(CredentialValue::parse),
                    })
            })
            .unwrap_or(NatsAuth::None);
        self.warn_ignored(&auth);

        let mut config = NatsConfig::new(self.servers(), auth);
        config.tls = self.tls(env.var(ENV_NATS_TLS_DISABLED).ok());
        config
    }

    /// Settings that only make sense next to another one are ignored on their
    /// own, the way the `nats` CLI ignores them. Say so instead of staying
    /// silent, since the server will reject the connection.
    fn warn_ignored(&self, auth: &NatsAuth) {
        if self.password.is_some() && non_empty(&self.user).is_none() {
            tracing::warn!(
                setting = ENV_NATS_PASSWORD,
                requires = ENV_NATS_USER,
                "setting is set without the one it needs, so it is ignored"
            );
        }
        if self.seed.is_some() && !matches!(auth, NatsAuth::Jwt { .. }) {
            tracing::warn!(
                setting = ENV_NATS_SEED,
                requires = ENV_NATS_JWT,
                "setting is set without the one it needs, so it is ignored"
            );
        }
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
