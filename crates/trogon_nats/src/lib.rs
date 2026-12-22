//! NATS building blocks for TrogonStack services.
//!
//! # Connecting
//!
//! The [`env`], [`auth`], [`tls`], [`settings`] and [`connect`] modules wire a
//! connection from environment variables, authentication, TLS and mutual TLS.
//! Configuration is read from the same variables the `nats` CLI uses
//! (`NATS_URL`, `NATS_CREDS`, `NATS_NKEY`, `NATS_USER`, `NATS_PASSWORD`,
//! `NATS_TOKEN`, `NATS_JWT`, `NATS_SEED`, `NATS_CERT`, `NATS_KEY`, `NATS_CA`)
//! plus `NATS_TLS_DISABLED`. TLS is on unless that last variable says otherwise.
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
pub mod client;
pub mod connect;
mod constants;
mod credential_value;
mod crypto;
pub mod env;
#[cfg(feature = "jetstream")]
pub mod jetstream;
#[cfg(feature = "test-support")]
pub mod mocks;
pub mod settings;
#[cfg(feature = "test-support")]
pub mod test_support;
pub mod tls;
#[cfg(feature = "opentelemetry")]
pub mod trace;
mod url;

pub use async_nats::{Client, ConnectOptions};
pub use auth::{NatsAuth, NatsConfig};
pub use connect::{
    connect, connect_once, connect_once_with, connect_options, connect_or_fail, connect_or_fail_with, connect_with,
    redact_server_userinfo, ConnectError,
};
pub use constants::*;
pub use credential_value::{CredentialValue, Location, NKeySeed, SettingError};
pub use env::{ReadEnv, SystemEnv};
pub use settings::NatsSettings;
pub use tls::{ClientCertificate, IncompleteClientCertificate, NatsTls, TlsMisconfiguration};
pub use url::ConflictingUrlCredentials;
