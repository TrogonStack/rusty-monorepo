use std::time::Duration;

pub const ENV_NATS_URL: &str = "NATS_URL";
pub const ENV_NATS_CREDS: &str = "NATS_CREDS";
pub const ENV_NATS_NKEY: &str = "NATS_NKEY";
pub const ENV_NATS_USER: &str = "NATS_USER";
pub const ENV_NATS_PASSWORD: &str = "NATS_PASSWORD";
pub const ENV_NATS_TOKEN: &str = "NATS_TOKEN";
pub const ENV_NATS_JWT: &str = "NATS_JWT";
pub const ENV_NATS_SEED: &str = "NATS_SEED";
pub const ENV_NATS_CERT: &str = "NATS_CERT";
pub const ENV_NATS_KEY: &str = "NATS_KEY";
pub const ENV_NATS_CA: &str = "NATS_CA";
/// Not part of ADR-64 and not supported: setting it is an error.
pub const ENV_NATS_CONTEXT: &str = "NATS_CONTEXT";
/// Not part of ADR-64 and not supported: setting it is an error.
pub const ENV_NATS_SOCKS_PROXY: &str = "NATS_SOCKS_PROXY";
pub const ENV_NATS_TLS_DISABLED: &str = "NATS_TLS_DISABLED";

/// Server used when `NATS_URL` is unset or empty.
pub const DEFAULT_NATS_URL: &str = "localhost:4222";

/// Stands in for the credential when a server address is shown.
pub(crate) const REDACTED: &str = "<redacted>";

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(30);

/// The number async-nats gives the first dial, both at startup and after every
/// disconnect, so that dial goes out without waiting.
pub(crate) const FIRST_CONNECT_ATTEMPT: usize = 1;

/// Prefixes of operator, account and user NKey seeds.
pub const SEED_PREFIXES: [&str; 3] = ["SO", "SA", "SU"];

/// Values of `NATS_TLS_DISABLED` that disable TLS, compared without regard to
/// letter case. Any other non-empty value is a configuration error.
pub const TLS_DISABLED_VALUES: [&str; 3] = ["true", "1", "yes"];
