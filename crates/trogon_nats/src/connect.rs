use crate::auth::{NatsAuth, NatsConfig};
use crate::auth_misconfiguration::AuthMisconfiguration;
use crate::constants::{
    ENV_NATS_CA, ENV_NATS_CERT, ENV_NATS_CREDS, ENV_NATS_JWT, ENV_NATS_KEY, ENV_NATS_PASSWORD, ENV_NATS_SEED,
    ENV_NATS_TLS_DISABLED, ENV_NATS_TOKEN, ENV_NATS_URL, ENV_NATS_USER, TLS_DISABLED_VALUES,
};
use crate::credential_value::SettingError;
use crate::crypto::ensure_default_provider;
use crate::identity::NatsIdentity;
use crate::tls::{NatsTls, TlsMisconfiguration};
use crate::unsupported::UnsupportedVariable;
use crate::url::NatsServer;
use crate::ReconnectPolicy;
use async_nats::{Client, ConnectErrorKind, ConnectOptions, Event};
use std::time::Duration;
use tracing::{info, instrument, warn};
use trogon_std::env::{ReadEnv, SystemEnv};

#[cfg(any(feature = "aws-lc-rs", feature = "ring"))]
use rustls::pki_types::pem::PemObject;
#[cfg(any(feature = "aws-lc-rs", feature = "ring"))]
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

mod signed;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConnectError {
    #[error("Invalid {ENV_NATS_CREDS}: {0}")]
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
    let opts = match &auth.identity {
        NatsIdentity::UserPassword { user, password } => {
            let password = password
                .resolve(env)
                .await
                .map_err(invalid_setting(ENV_NATS_PASSWORD))?;
            opts.user_and_password(user.clone(), password)
        }
        NatsIdentity::None => opts,
        NatsIdentity::Credentials(location) => signed::creds_file(opts, location).await?,
        NatsIdentity::NKey(location) => signed::nkey(opts, location).await?,
        NatsIdentity::Jwt { jwt, seed } => signed::jwt(opts, jwt, seed.as_ref(), env).await?,
    };
    match &auth.token {
        Some(token) => {
            let value = token.value.resolve(env).await.map_err(invalid_setting(token.setting))?;
            Ok(opts.token(value))
        }
        None => Ok(opts),
    }
}

fn auth(config: &NatsConfig) -> Result<&NatsAuth, ConnectError> {
    config.auth.as_ref().map_err(invalid_auth_setting)
}

fn invalid_auth_setting(misconfiguration: &AuthMisconfiguration) -> ConnectError {
    match misconfiguration {
        AuthMisconfiguration::SeedWithoutJwt => ConnectError::InvalidSetting {
            setting: ENV_NATS_SEED,
            error: SettingError::MissingCompanion(ENV_NATS_JWT),
        },
        AuthMisconfiguration::TwoTokens => ConnectError::InvalidSetting {
            setting: ENV_NATS_TOKEN,
            error: SettingError::SecondToken(ENV_NATS_USER),
        },
    }
}

fn unsupported(config: &NatsConfig) -> Result<(), ConnectError> {
    match config.unsupported_error {
        Some(UnsupportedVariable(setting)) => Err(invalid_setting(setting)(SettingError::UnsupportedVariable)),
        None => Ok(()),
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
        validate_certificate(cert).map_err(invalid_setting(ENV_NATS_CERT))?;
        validate_private_key(key).map_err(invalid_setting(ENV_NATS_KEY))?;
        opts = opts.add_client_certificate(cert.to_path_buf(), key.to_path_buf());
    }
    if let Some(ca) = ca {
        let ca = ca.path().map_err(invalid_setting(ENV_NATS_CA))?;
        validate_certificate(ca).map_err(invalid_setting(ENV_NATS_CA))?;
        opts = opts.add_root_certificates(ca.to_path_buf());
    }
    Ok(opts)
}

/// async-nats reads TLS files only when it dials, and with retries on the
/// initial connect a missing file would turn into an endless reconnect loop
/// instead of an error. Checking up front makes a typo fail fast.
fn validate_certificate(path: &std::path::Path) -> Result<(), SettingError> {
    validate_certificate_file(path).map_err(|source| SettingError::Read {
        path: path.to_path_buf(),
        source,
    })
}

fn validate_private_key(path: &std::path::Path) -> Result<(), SettingError> {
    validate_private_key_file(path).map_err(|source| SettingError::Read {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(any(feature = "aws-lc-rs", feature = "ring"))]
fn validate_certificate_file(path: &std::path::Path) -> std::io::Result<()> {
    let certificates = CertificateDer::pem_file_iter(path)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()))?;
    if certificates.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "PEM file contains no certificates",
        ));
    }
    Ok(())
}

#[cfg(not(any(feature = "aws-lc-rs", feature = "ring")))]
fn validate_certificate_file(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::File::open(path).map(drop)
}

#[cfg(any(feature = "aws-lc-rs", feature = "ring"))]
fn validate_private_key_file(path: &std::path::Path) -> std::io::Result<()> {
    PrivateKeyDer::from_pem_file(path)
        .map(|_| ())
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()))
}

#[cfg(not(any(feature = "aws-lc-rs", feature = "ring")))]
fn validate_private_key_file(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::File::open(path).map(drop)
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

fn check(config: &NatsConfig) -> Result<(&NatsAuth, &NatsTls), ConnectError> {
    if config.servers.is_empty() {
        return Err(ConnectError::NoServers);
    }
    unsupported(config)?;
    let tls = tls(config)?;
    if config.url_credentials_error.is_some() {
        return Err(invalid_setting(ENV_NATS_URL)(SettingError::ConflictingUserinfo));
    }
    Ok((auth(config)?, tls))
}

/// Builds [`ConnectOptions`] with `config`'s authentication and TLS applied and
/// nothing else, for callers that add their own event callback, inbox prefix,
/// client name, or metrics before connecting to `config.servers` themselves.
///
/// Misconfigured settings are reported here, `env` resolves `env://` references,
/// and the rustls default crypto provider is installed if none is yet.
pub async fn connect_options(config: &NatsConfig, env: &impl ReadEnv) -> Result<ConnectOptions, ConnectError> {
    let (auth, tls) = check(config)?;
    ensure_default_provider();
    let opts = apply_auth(ConnectOptions::new(), auth, env).await?;
    apply_tls(opts, tls)
}

async fn prepare(config: &NatsConfig) -> Result<ConnectOptions, ConnectError> {
    let (auth, tls) = check(config)?;
    let servers = servers_for_logging(&config.servers);
    info!(
        servers = ?servers,
        auth = %auth.description(),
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
    let auth = config.auth_description();
    match result {
        Ok(client) => {
            info!(servers = ?servers_for_logging(&config.servers), auth, "Connected to NATS");
            Ok(client)
        }
        Err(error) => {
            let error = without_address(error);
            warn!(
                error = %error,
                servers = ?servers_for_logging(&config.servers),
                auth,
                "Failed to connect to NATS"
            );
            Err(ConnectError::ConnectionFailed {
                servers: servers_for_logging(&config.servers)
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                error,
            })
        }
    }
}

/// Drops the source of a parse error, because it can quote a piece of the
/// address, and a malformed address may hold a credential.
fn without_address(error: async_nats::ConnectError) -> async_nats::ConnectError {
    match error.kind() {
        kind @ ConnectErrorKind::ServerParse => async_nats::ConnectError::new(kind),
        _ => error,
    }
}

fn servers_for_logging(servers: &[NatsServer]) -> Vec<&str> {
    servers.iter().map(NatsServer::loggable).collect()
}

/// `server` with the user name, password, or token it carries replaced by
/// `<redacted>`, so the address can be logged or shown without the credential
/// a NATS URL may hold.
///
/// A password may carry an unescaped `/`, `?`, or `#`, which makes an `@` in a
/// path indistinguishable from the end of userinfo, so everything up to the
/// last `@` is redacted rather than risk showing a secret.
pub fn redact_server_userinfo(server: &str) -> String {
    crate::url::redact_server_userinfo(server)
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
        auth = %config.auth_description(),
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
            .reconnect_delay_callback(reconnect_callback(config.reconnect_policy)),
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
        auth = %config.auth_description(),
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
            .reconnect_delay_callback(reconnect_callback(config.reconnect_policy)),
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
/// in [`NatsAuth::token`] so it is never read as a `file://` or `env://` reference.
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
        auth: Ok(auth),
        url_credentials_error: None,
        ..config.clone()
    };
    let opts = prepare(&config).await?;
    let opts = opts
        .connection_timeout(connection_timeout)
        .reconnect_delay_callback(reconnect_callback(config.reconnect_policy))
        .max_reconnects(config.servers.len());
    let result = customize(opts).connect(&config.servers).await;
    connected(&config, result)
}

fn reconnect_callback(policy: ReconnectPolicy) -> impl Fn(usize) -> Duration + Send + Sync + 'static {
    move |attempts| {
        let delay = policy.delay(attempts);
        if delay > Duration::ZERO {
            info!(attempts, delay_secs = delay.as_secs_f64(), "NATS reconnect delay");
        }
        delay
    }
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;
