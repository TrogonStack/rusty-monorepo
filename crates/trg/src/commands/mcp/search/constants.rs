use std::time::Duration;

pub(super) const MAX_CONCURRENT_SERVERS: usize = 8;
pub(super) const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(30);
