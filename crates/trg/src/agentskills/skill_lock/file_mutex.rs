//! Cross-process mutex over `<path>.lock`, wire-compatible with the upstream CLI so both
//! tools can serialize on the same global lock.
//!
//! A holder writes a `pid:random` token into the mutex file. A waiter breaks a mutex older than
//! [`STALE_AFTER`] only while holding `<mutex>.recover`, and re-checks the mutex is still the same
//! file, so a slow holder never has a replacement lock unlinked from under it.

mod constants;
use constants::{ACQUIRE_TIMEOUT, RECOVER_WAIT_TIMEOUT, STALE_AFTER};

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use aws_lc_rs::rand;

use super::atomic_write::random_hex;
use super::error::LockError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoverOutcome {
    Acquired,
    Unavailable,
    Busy,
}

/// Runs `body` while holding the mutex for `path`. Not reentrant.
pub fn with_file_lock<T>(path: &Path, body: impl FnOnce() -> T) -> Result<T, LockError> {
    let absolute = std::path::absolute(path).map_err(|error| LockError::io(path, error))?;
    let mut mutex_name = absolute.into_os_string();
    mutex_name.push(".lock");
    let mutex = PathBuf::from(mutex_name);
    let mut recover_name = mutex.clone().into_os_string();
    recover_name.push(".recover");
    let recover = PathBuf::from(recover_name);

    let token = format!(
        "{}:{}",
        std::process::id(),
        random_hex(6).map_err(|error| LockError::io(&mutex, error))?
    );
    acquire(&mutex, &recover, &token)?;

    let result = body();

    let release = || {
        if fs::read_to_string(&mutex).is_ok_and(|current| current == token) {
            let _ = fs::remove_file(&mutex);
        }
    };
    if with_recover_lock(&recover, true, release) == RecoverOutcome::Unavailable {
        release();
    }
    Ok(result)
}

fn acquire(mutex: &Path, recover: &Path, token: &str) -> Result<(), LockError> {
    let deadline = Instant::now() + ACQUIRE_TIMEOUT;
    loop {
        match OpenOptions::new().write(true).create_new(true).open(mutex) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(token.as_bytes()) {
                    drop(file);
                    let _ = fs::remove_file(mutex);
                    return Err(LockError::io(mutex, error));
                }
                return Ok(());
            }
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(LockError::io(mutex, error)),
            Err(_) => {}
        }

        let current = fs::symlink_metadata(mutex).ok();
        if current.as_ref().is_some_and(|meta| !meta.is_file()) || Instant::now() >= deadline {
            return Err(LockError::Busy {
                path: mutex.to_path_buf(),
            });
        }
        if let Some(meta) = &current {
            if is_stale(meta) && break_stale(mutex, recover, meta) && Instant::now() < deadline {
                continue;
            }
        }
        if Instant::now() >= deadline {
            return Err(LockError::Busy {
                path: mutex.to_path_buf(),
            });
        }
        sleep(jitter(10, 15));
    }
}

fn is_stale(meta: &fs::Metadata) -> bool {
    meta.modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age > STALE_AFTER)
}

fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    a.modified().ok() == b.modified().ok() && a.ino() == b.ino()
}

fn break_stale(mutex: &Path, recover: &Path, stale: &fs::Metadata) -> bool {
    let mut removed = false;
    with_recover_lock(recover, false, || {
        let still_stale = fs::symlink_metadata(mutex)
            .ok()
            .filter(|current| current.is_file() && is_stale(current) && same_file(current, stale));
        if still_stale.is_some() {
            removed = fs::remove_file(mutex).is_ok();
        }
    });
    removed
}

fn with_recover_lock(recover: &Path, wait: bool, body: impl FnOnce()) -> RecoverOutcome {
    let deadline = Instant::now() + RECOVER_WAIT_TIMEOUT;
    loop {
        match OpenOptions::new().write(true).create_new(true).open(recover) {
            Ok(_) => break,
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return RecoverOutcome::Unavailable,
            Err(_) => {}
        }
        let current = fs::symlink_metadata(recover).ok();
        if current.as_ref().is_some_and(|meta| !meta.is_file()) {
            return RecoverOutcome::Unavailable;
        }
        if Instant::now() >= deadline {
            return RecoverOutcome::Busy;
        }
        if current.as_ref().is_some_and(is_stale) {
            let removed = fs::remove_file(recover).is_ok();
            if removed && Instant::now() < deadline {
                continue;
            }
        }
        if !wait || Instant::now() >= deadline {
            return RecoverOutcome::Busy;
        }
        sleep(jitter(5, 10));
    }

    body();
    let _ = fs::remove_file(recover);
    RecoverOutcome::Acquired
}

fn jitter(base_ms: u64, spread_ms: u64) -> Duration {
    let mut byte = [0u8; 1];
    let extra = if rand::fill(&mut byte).is_ok() {
        u64::from(byte[0]) % spread_ms
    } else {
        0
    };
    Duration::from_millis(base_ms + extra)
}

#[cfg(test)]
#[path = "file_mutex_tests.rs"]
mod tests;
