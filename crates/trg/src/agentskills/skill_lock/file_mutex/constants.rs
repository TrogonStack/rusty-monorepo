use std::time::Duration;

pub const ACQUIRE_TIMEOUT: Duration = Duration::from_millis(10_000);

pub const STALE_AFTER: Duration = Duration::from_millis(5_000);

pub const RECOVER_WAIT_TIMEOUT: Duration = Duration::from_millis(2_000);
