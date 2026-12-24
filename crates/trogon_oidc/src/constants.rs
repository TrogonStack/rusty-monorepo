use std::time::Duration;

pub(crate) const JWKS_CACHE_TTL: Duration = Duration::from_secs(300);
/// The shortest time between JWKS requests made to verify a token the cached set
/// could not, or after a failure.
pub(crate) const JWKS_REFRESH_INTERVAL: Duration = Duration::from_secs(10);
pub(crate) const MAX_DISCOVERY_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_JWKS_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_TOKEN_RESPONSE_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_TOKEN_BYTES: usize = 128 * 1024;
/// Covers connecting, sending, and reading the whole response body.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
