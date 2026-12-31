//! NATS building blocks for TrogonStack services.
//!
//! # Connecting
//!
//! The [`trogon_std::env`], [`auth`], [`tls`], [`settings`] and [`connect`]
//! modules wire a connection from environment variables, authentication, TLS
//! and mutual TLS.
//! The resolver implements NATS ADR-64 (NATS Client Connection Environment
//! Variables) and reads `NATS_URL`, `NATS_USER`, `NATS_PASSWORD`, `NATS_TOKEN`,
//! `NATS_CREDS`, `NATS_NKEY`, `NATS_JWT`, `NATS_SEED`, `NATS_CERT`, `NATS_KEY`
//! and `NATS_CA`. `NATS_CONTEXT` and `NATS_SOCKS_PROXY` are rejected. As an
//! extension, TLS is on unless `NATS_TLS_DISABLED` says otherwise.
//!
//! ```no_run
//! # async fn run() -> Result<(), trogon_nats::ConnectError> {
//! use trogon_nats::{connect, DEFAULT_TIMEOUT, NatsConfig, SystemEnv};
//!
//! let config = NatsConfig::from_env(&SystemEnv);
//! let client = connect(&config, DEFAULT_TIMEOUT).await?;
//! # drop(client);
//! # Ok(())
//! # }
//! ```
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod auth;
mod auth_misconfiguration;
pub mod client;
pub mod connect;
mod constants;
mod credential_value;
mod crypto;
mod identity;
#[cfg(feature = "jetstream")]
pub mod jetstream;
#[cfg(feature = "test-support")]
pub mod mocks;
mod reconnect;
pub mod settings;
#[cfg(feature = "opentelemetry")]
pub mod telemetry;
#[cfg(feature = "test-support")]
pub mod test_support;
pub mod tls;
mod token;
mod unsupported;
mod url;

pub use async_nats::{Client, ConnectOptions};
pub use auth::{NatsAuth, NatsConfig};
pub use auth_misconfiguration::AuthMisconfiguration;
pub use connect::{
    connect, connect_once, connect_once_with, connect_options, connect_or_fail, connect_or_fail_with, connect_with,
    redact_server_userinfo, ConnectError,
};
pub use constants::*;
pub use credential_value::{CredentialValue, EnvLookupError, Location, SettingError};
pub use identity::NatsIdentity;
pub use reconnect::ReconnectPolicy;
pub use settings::NatsSettings;
pub use tls::{ClientCertificate, IncompleteClientCertificate, NatsTls, TlsMisconfiguration};
pub use token::NatsToken;
pub use trogon_std::env::{ReadEnv, SystemEnv};
pub use unsupported::UnsupportedVariable;
pub use url::{ConflictingUrlCredentials, NatsServer, NatsUrl, NatsUrls};
