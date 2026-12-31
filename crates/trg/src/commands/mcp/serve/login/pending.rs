//! Single-use values waiting for the next step of a login.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use oauth2::CsrfToken;

use super::super::constants::PENDING_CAPACITY;

pub(super) struct Pending<T> {
    lifetime: Duration,
    entries: Mutex<VecDeque<Entry<T>>>,
}

struct Entry<T> {
    key: String,
    expires: Instant,
    value: T,
}

/// An unguessable value: 256 bits, URL safe.
pub(super) fn secret() -> String {
    CsrfToken::new_random_len(32).secret().clone()
}

impl<T> Pending<T> {
    pub(super) fn lasting(lifetime: Duration) -> Self {
        Self {
            lifetime,
            entries: Mutex::new(VecDeque::new()),
        }
    }

    /// The key to [`Pending::take`] `value` back with.
    pub(super) fn insert(&self, value: T) -> Option<String> {
        let key = secret();
        self.insert_as(key.clone(), value).then_some(key)
    }

    pub(super) fn insert_as(&self, key: String, value: T) -> bool {
        let Ok(mut entries) = self.entries.lock() else {
            return false;
        };
        let now = Instant::now();
        entries.retain(|entry| entry.expires > now);
        while entries.len() >= PENDING_CAPACITY {
            entries.pop_front();
        }
        entries.push_back(Entry {
            key,
            expires: now + self.lifetime,
            value,
        });
        true
    }

    pub(super) fn take(&self, key: &str) -> Option<T> {
        let mut entries = self.entries.lock().ok()?;
        let at = entries.iter().position(|entry| entry.key == key)?;
        let entry = entries.remove(at)?;
        (entry.expires > Instant::now()).then_some(entry.value)
    }
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod tests;
