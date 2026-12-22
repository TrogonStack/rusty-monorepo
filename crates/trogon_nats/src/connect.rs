use crate::auth::{NatsAuth, NatsConfig};
use crate::constants::{
    ENV_NATS_CA, ENV_NATS_CERT, ENV_NATS_KEY, ENV_NATS_PASSWORD, ENV_NATS_TLS_DISABLED, ENV_NATS_TOKEN, ENV_NATS_URL,
    FIRST_CONNECT_ATTEMPT, MAX_RECONNECT_DELAY, TLS_DISABLED_VALUES,
};
use crate::credential_value::SettingError;
use crate::crypto::ensure_default_provider;
use crate::env::{ReadEnv, SystemEnv};
use crate::tls::{NatsTls, TlsMisconfiguration};
use async_nats::{Client, ConnectOptions, Event};
use std::time::Duration;
use tracing::{info, instrument, warn};

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConnectError {
    #[error("Failed to load credentials file: {0}")]
    InvalidCredentials(#[source] std::io::Error),
    #[error("Invalid {setting}: {error}")]
    InvalidSetting {
        setting: &'static str,
        #[source]
        error: SettingError,
    },
    /// The message names only the kind of failure. The servers, and a source that
    /// can name one such as a TLS hostname mismatch, stay out of it because
    /// callers forward it to remote clients; the connect functions log both.
    #[error("Failed to connect to NATS: {}", error.kind())]
    ConnectionFailed {
        servers: Vec<String>,
        #[source]
        error: async_nats::ConnectError,
    },
    #[error("No NATS servers to connect to")]
    NoServers,
}

fn reconnect_delay(attempts: usize) -> Duration {
    if attempts <= FIRST_CONNECT_ATTEMPT {
        return Duration::ZERO;
    }
    let delay = Duration::from_secs(std::cmp::min(
        MAX_RECONNECT_DELAY.as_secs(),
        2u64.saturating_pow(attempts as u32),
    ));
    info!(attempts, delay_secs = delay.as_secs(), "NATS reconnect delay");
    delay
}

fn log_event(event: &Event) {
    match event {
        Event::Connected => info!("NATS connected"),
        Event::Disconnected => warn!("NATS disconnected - will attempt reconnect"),
        Event::ServerError(err) => warn!(error = %err, "NATS server error"),
        Event::ClientError(err) => warn!(error = %err, "NATS client error"),
        Event::SlowConsumer(sid) => warn!(sid, "NATS slow consumer detected"),
        Event::LameDuckMode => warn!("NATS server entering lame duck mode"),
        Event::Closed => info!("NATS connection closed"),
        Event::Draining => info!("NATS connection draining"),
    }
}

fn log_events(opts: ConnectOptions) -> ConnectOptions {
    opts.event_callback(|event| async move { log_event(&event) })
}

fn invalid_setting(setting: &'static str) -> impl Fn(SettingError) -> ConnectError {
    move |error| ConnectError::InvalidSetting { setting, error }
}

async fn apply_auth(opts: ConnectOptions, auth: &NatsAuth, env: &impl ReadEnv) -> Result<ConnectOptions, ConnectError> {
    match auth {
        NatsAuth::UserPassword { user, password } => {
            let password = password
                .resolve(env)
                .await
                .map_err(invalid_setting(ENV_NATS_PASSWORD))?;
            Ok(opts.user_and_password(user.clone(), password))
        }
        NatsAuth::Token(token) => {
            let token = token.resolve(env).await.map_err(invalid_setting(ENV_NATS_TOKEN))?;
            Ok(opts.token(token))
        }
        NatsAuth::None => Ok(opts),
        NatsAuth::Credentials(_) | NatsAuth::NKey(_) | NatsAuth::Jwt { .. } => signed::apply(opts, auth, env).await,
    }
}

/// Authentication that signs the server's nonce with an NKey.
#[cfg(feature = "nkeys")]
mod signed {
    use super::{invalid_setting, ConnectError, ConnectOptions, NatsAuth, ReadEnv, SettingError};
    use crate::constants::{ENV_NATS_CREDS, ENV_NATS_JWT, ENV_NATS_NKEY, ENV_NATS_SEED};
    use crate::credential_value::CredentialValue;
    use async_nats::AuthError;
    use nkeys::KeyPair;
    use std::sync::Arc;
    use tracing::{info, warn};

    pub(super) async fn apply(
        opts: ConnectOptions,
        auth: &NatsAuth,
        env: &impl ReadEnv,
    ) -> Result<ConnectOptions, ConnectError> {
        match auth {
            NatsAuth::Credentials(location) => {
                let path = location.path().map_err(invalid_setting(ENV_NATS_CREDS))?;
                info!(path = %path.display(), "Using credentials file");
                opts.credentials_file(path).await.map_err(|e| {
                    warn!(error = %e, path = %path.display(), "Failed to load credentials file");
                    ConnectError::InvalidCredentials(e)
                })
            }
            NatsAuth::NKey(seed) => {
                let seed = seed.resolve(env).await.map_err(invalid_setting(ENV_NATS_NKEY))?;
                Ok(opts.nkey(seed))
            }
            NatsAuth::Jwt { jwt, seed } => {
                let jwt = resolve_jwt(jwt, env).await?;
                match seed {
                    Some(seed) => {
                        let seed = seed.resolve(env).await.map_err(invalid_setting(ENV_NATS_SEED))?;
                        let key_pair =
                            Arc::new(KeyPair::from_seed(seed.trim()).map_err(|e| {
                                invalid_setting(ENV_NATS_SEED)(SettingError::InvalidSeed(e.to_string()))
                            })?);
                        Ok(opts.jwt(jwt, jwt_signer(key_pair)))
                    }
                    None => Ok(opts.jwt(jwt, |_| std::future::ready(Ok(Vec::new())))),
                }
            }
            NatsAuth::UserPassword { .. } | NatsAuth::Token(_) | NatsAuth::None => Ok(opts),
        }
    }

    pub(super) async fn resolve_jwt(jwt: &CredentialValue, env: &impl ReadEnv) -> Result<String, ConnectError> {
        let jwt = jwt.resolve(env).await.map_err(invalid_setting(ENV_NATS_JWT))?;
        Ok(jwt.trim().to_owned())
    }

    pub(super) fn jwt_signer(
        key_pair: Arc<KeyPair>,
    ) -> impl Fn(Vec<u8>) -> std::future::Ready<Result<Vec<u8>, AuthError>> + Send + Sync + 'static {
        move |nonce| std::future::ready(key_pair.sign(&nonce).map_err(AuthError::new))
    }
}

/// Without the `nkeys` feature these methods cannot sign, so connecting with one
/// fails rather than going out unauthenticated.
#[cfg(not(feature = "nkeys"))]
mod signed {
    use super::{invalid_setting, ConnectError, ConnectOptions, NatsAuth, ReadEnv, SettingError};
    use crate::constants::{ENV_NATS_CREDS, ENV_NATS_JWT, ENV_NATS_NKEY};

    pub(super) async fn apply(
        _opts: ConnectOptions,
        auth: &NatsAuth,
        _env: &impl ReadEnv,
    ) -> Result<ConnectOptions, ConnectError> {
        let setting = match auth {
            NatsAuth::Credentials(_) => ENV_NATS_CREDS,
            NatsAuth::NKey(_) => ENV_NATS_NKEY,
            _ => ENV_NATS_JWT,
        };
        Err(invalid_setting(setting)(SettingError::FeatureDisabled("nkeys")))
    }
}

fn apply_tls(opts: ConnectOptions, tls: &NatsTls) -> Result<ConnectOptions, ConnectError> {
    let NatsTls::Enabled { ca, client_cert } = tls else {
        return Ok(opts);
    };
    let mut opts = opts.require_tls(true);
    if let Some(client) = client_cert {
        let cert = client.cert.path().map_err(invalid_setting(ENV_NATS_CERT))?;
        let key = client.key.path().map_err(invalid_setting(ENV_NATS_KEY))?;
        opts = opts.add_client_certificate(cert.to_path_buf(), key.to_path_buf());
    }
    if let Some(ca) = ca {
        let ca = ca.path().map_err(invalid_setting(ENV_NATS_CA))?;
        opts = opts.add_root_certificates(ca.to_path_buf());
    }
    Ok(opts)
}

fn tls(config: &NatsConfig) -> Result<&NatsTls, ConnectError> {
    config.tls.as_ref().map_err(invalid_tls_setting)
}

fn invalid_tls_setting(misconfiguration: &TlsMisconfiguration) -> ConnectError {
    match misconfiguration {
        TlsMisconfiguration::IncompleteClientCertificate(incomplete) => ConnectError::InvalidSetting {
            setting: incomplete.present_setting(),
            error: SettingError::MissingCompanion(incomplete.missing_setting()),
        },
        TlsMisconfiguration::UnrecognizedDisabledValue(value) => ConnectError::InvalidSetting {
            setting: ENV_NATS_TLS_DISABLED,
            error: SettingError::UnrecognizedValue {
                value: value.clone(),
                accepted: &TLS_DISABLED_VALUES,
            },
        },
        TlsMisconfiguration::DisabledAlongside(setting) => ConnectError::InvalidSetting {
            setting: ENV_NATS_TLS_DISABLED,
            error: SettingError::ConflictsWith(setting),
        },
    }
}

fn check(config: &NatsConfig) -> Result<&NatsTls, ConnectError> {
    if config.servers.is_empty() {
        return Err(ConnectError::NoServers);
    }
    let tls = tls(config)?;
    if config.url_credentials.is_err() {
        return Err(invalid_setting(ENV_NATS_URL)(SettingError::ConflictingUserinfo));
    }
    Ok(tls)
}

/// Builds [`ConnectOptions`] with `config`'s authentication and TLS applied and
/// nothing else, for callers that add their own event callback, inbox prefix,
/// client name, or metrics before connecting to `config.servers` themselves.
///
/// Misconfigured settings are reported here, `env` resolves `env://` references,
/// and the rustls default crypto provider is installed if none is yet.
pub async fn connect_options(config: &NatsConfig, env: &impl ReadEnv) -> Result<ConnectOptions, ConnectError> {
    let tls = check(config)?;
    ensure_default_provider();
    let opts = apply_auth(ConnectOptions::new(), &config.auth, env).await?;
    apply_tls(opts, tls)
}

async fn prepare(config: &NatsConfig) -> Result<ConnectOptions, ConnectError> {
    let tls = check(config)?;
    let servers = servers_for_logging(&config.servers);
    info!(
        servers = ?servers,
        auth = config.auth.description(),
        tls = tls.description(),
        "Connecting to NATS"
    );
    if *tls == NatsTls::Disabled {
        warn!(
            servers = ?servers,
            "NATS TLS is disabled, which is only for tests and local debugging"
        );
    }
    connect_options(config, &SystemEnv).await
}

fn connected(config: &NatsConfig, result: Result<Client, async_nats::ConnectError>) -> Result<Client, ConnectError> {
    let auth = config.auth.description();
    match result {
        Ok(client) => {
            info!(servers = ?servers_for_logging(&config.servers), auth, "Connected to NATS");
            Ok(client)
        }
        Err(error) => {
            warn!(
                error = %error,
                servers = ?servers_for_logging(&config.servers),
                auth,
                "Failed to connect to NATS"
            );
            Err(ConnectError::ConnectionFailed {
                servers: config.servers.clone(),
                error,
            })
        }
    }
}

fn servers_for_logging(servers: &[String]) -> Vec<String> {
    servers.iter().map(|server| redact_server_userinfo(server)).collect()
}

/// `server` with the user name, password, or token it carries replaced by
/// `<redacted>`, so the address can be logged or shown without the credential
/// a NATS URL may hold.
///
/// A password may carry an unescaped `/`, `?`, or `#`, which makes an `@` in a
/// path indistinguishable from the end of userinfo, so everything up to the
/// last `@` is redacted rather than risk showing a secret.
pub fn redact_server_userinfo(server: &str) -> String {
    let authority_start = server.find("://").map_or(0, |scheme_end| scheme_end + 3);
    let Some(userinfo_end) = server[authority_start..].rfind('@') else {
        return server.to_owned();
    };
    let userinfo_end = authority_start + userinfo_end;

    format!("{}<redacted>{}", &server[..authority_start], &server[userinfo_end..])
}

/// Returns before any server answers and keeps dialing, then reconnecting, in
/// the background, so it only fails on settings it cannot use. Events are
/// logged through `tracing`.
pub async fn connect(config: &NatsConfig, connection_timeout: Duration) -> Result<Client, ConnectError> {
    connect_with(config, connection_timeout, |opts| opts).await
}

/// [`connect`] with `customize` applied to the options after the defaults, so it
/// can add a client name or inbox prefix, or replace the default event logging
/// with its own `event_callback`. `env://` references resolve against the
/// process environment; use [`connect_options`] to resolve against another.
#[instrument(
    name = "nats.connect",
    skip_all,
    fields(
        servers = ?servers_for_logging(&config.servers),
        auth = %config.auth.description(),
        timeout_secs = connection_timeout.as_secs(),
    )
)]
pub async fn connect_with(
    config: &NatsConfig,
    connection_timeout: Duration,
    customize: impl FnOnce(ConnectOptions) -> ConnectOptions,
) -> Result<Client, ConnectError> {
    let opts = prepare(config).await?;
    let opts = log_events(
        opts.retry_on_initial_connect()
            .connection_timeout(connection_timeout)
            .reconnect_delay_callback(reconnect_delay),
    );
    let result = customize(opts).connect(&config.servers).await;
    connected(config, result)
}

/// Dials each server once and fails when none answers, so a process that
/// cannot reach NATS at startup stops with the reason. Once connected it
/// reconnects in the background for good, as [`connect`] does.
pub async fn connect_or_fail(config: &NatsConfig, connection_timeout: Duration) -> Result<Client, ConnectError> {
    connect_or_fail_with(config, connection_timeout, |opts| opts).await
}

/// [`connect_or_fail`] with `customize` applied as in [`connect_with`].
#[instrument(
    name = "nats.connect",
    skip_all,
    fields(
        servers = ?servers_for_logging(&config.servers),
        auth = %config.auth.description(),
        timeout_secs = connection_timeout.as_secs(),
    )
)]
pub async fn connect_or_fail_with(
    config: &NatsConfig,
    connection_timeout: Duration,
    customize: impl FnOnce(ConnectOptions) -> ConnectOptions,
) -> Result<Client, ConnectError> {
    let opts = prepare(config).await?;
    let opts = log_events(
        opts.connection_timeout(connection_timeout)
            .reconnect_delay_callback(reconnect_delay),
    );
    let result = customize(opts).connect(&config.servers).await;
    connected(config, result)
}

/// Makes a single pass over the servers with `auth` in place of the configured
/// authentication and fails once that pass does, for a connection that serves
/// one request. TLS follows the same settings as [`connect`].
///
/// A connection that drops after it was made redials at most once per configured
/// server and then closes for good, so it cannot go on dialing with the caller's
/// token after its request is over.
///
/// Give a caller's token as [`CredentialValue::Literal`](crate::CredentialValue::Literal)
/// so it is never read as a `file://` or `env://` reference.
pub async fn connect_once(
    config: &NatsConfig,
    auth: NatsAuth,
    connection_timeout: Duration,
) -> Result<Client, ConnectError> {
    connect_once_with(config, auth, connection_timeout, |opts| opts).await
}

/// [`connect_once`] with `customize` applied as in [`connect_with`]. No event
/// logging is installed by default.
#[instrument(
    name = "nats.connect",
    skip_all,
    fields(
        servers = ?servers_for_logging(&config.servers),
        auth = %auth.description(),
        timeout_secs = connection_timeout.as_secs(),
    )
)]
pub async fn connect_once_with(
    config: &NatsConfig,
    auth: NatsAuth,
    connection_timeout: Duration,
    customize: impl FnOnce(ConnectOptions) -> ConnectOptions,
) -> Result<Client, ConnectError> {
    let config = NatsConfig {
        auth,
        url_credentials: Ok(()),
        ..config.clone()
    };
    let opts = prepare(&config).await?;
    let opts = opts
        .connection_timeout(connection_timeout)
        .max_reconnects(config.servers.len());
    let result = customize(opts).connect(&config.servers).await;
    connected(&config, result)
}

#[cfg(test)]
mod tests;
