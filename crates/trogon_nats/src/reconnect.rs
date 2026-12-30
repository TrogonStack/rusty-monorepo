use std::time::Duration;

use crate::constants::{FIRST_CONNECT_ATTEMPT, MAX_RECONNECT_DELAY};

/// Reconnect backoff for a NATS connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    first_attempt_without_delay: usize,
    max_delay: Duration,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            first_attempt_without_delay: FIRST_CONNECT_ATTEMPT,
            max_delay: MAX_RECONNECT_DELAY,
        }
    }
}

impl ReconnectPolicy {
    /// Creates an exponential backoff policy with a caller-selected first
    /// attempt threshold and maximum delay.
    pub const fn new(first_attempt_without_delay: usize, max_delay: Duration) -> Self {
        Self {
            first_attempt_without_delay,
            max_delay,
        }
    }

    pub const fn first_attempt_without_delay(self) -> usize {
        self.first_attempt_without_delay
    }

    pub const fn max_delay(self) -> Duration {
        self.max_delay
    }

    pub fn delay(self, attempts: usize) -> Duration {
        if attempts <= self.first_attempt_without_delay {
            return Duration::ZERO;
        }
        Duration::from_secs(2u64.saturating_pow(attempts as u32)).min(self.max_delay)
    }
}
