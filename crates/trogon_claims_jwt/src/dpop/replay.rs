use std::collections::{HashSet, VecDeque};
use std::num::NonZeroUsize;

use sha2::{Digest, Sha256};
use trogon_claims_middleware::VerificationError::{self, Invalid, Unavailable};

pub(super) struct ReplayWindow {
    capacity: NonZeroUsize,
    admitted: HashSet<[u8; 32]>,
    arrivals: VecDeque<(i64, [u8; 32])>,
}

impl ReplayWindow {
    pub(super) fn new(capacity: NonZeroUsize) -> Self {
        Self {
            capacity,
            admitted: HashSet::new(),
            arrivals: VecDeque::new(),
        }
    }

    pub(super) fn admit(&mut self, jkt: &str, jti: &str, issued: i64, now: i64) -> Result<(), VerificationError> {
        const WINDOW_SECONDS: i64 = 60;
        if issued > now || issued <= now - WINDOW_SECONDS {
            return Err(Invalid);
        }
        if self.arrivals.back().is_some_and(|(last, _)| *last > now) {
            return Err(Unavailable);
        }
        while let Some((received, key)) = self.arrivals.front() {
            if *received > now - WINDOW_SECONDS {
                break;
            }
            self.admitted.remove(key);
            self.arrivals.pop_front();
        }

        // RFC 7638 SHA-256 thumbprints have fixed width. Keep one digest per key and ID.
        let key: [u8; 32] = Sha256::new().chain_update(jkt).chain_update(jti).finalize().into();
        if self.admitted.contains(&key) {
            return Err(Invalid);
        }
        if self.admitted.len() >= self.capacity.get() {
            return Err(Unavailable);
        }
        self.admitted.insert(key);
        self.arrivals.push_back((now, key));
        Ok(())
    }
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod tests;
