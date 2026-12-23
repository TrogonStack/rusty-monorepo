use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::constants::{LOCK_POLL, LOCK_STALE_AFTER, LOCK_TIMEOUT};
use super::error::SettingsError;

/// Held while one process rewrites a config file, so two `config set` calls
/// cannot each read the old text and lose the other's change.
pub struct ConfigLock {
    lock_path: PathBuf,
}

impl ConfigLock {
    pub fn acquire(target: &Path) -> Result<Self, SettingsError> {
        let mut lock_name = target.as_os_str().to_owned();
        lock_name.push(".lock");
        let lock_path = PathBuf::from(lock_name);
        let started = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&lock_path) {
                Ok(_) => return Ok(Self { lock_path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if is_stale(&lock_path) {
                        let _ = fs::remove_file(&lock_path);
                        continue;
                    }
                    if started.elapsed() >= LOCK_TIMEOUT {
                        return Err(SettingsError::LockBusy {
                            path: target.to_path_buf(),
                            lock: lock_path,
                        });
                    }
                    std::thread::sleep(LOCK_POLL);
                }
                Err(source) => {
                    return Err(SettingsError::Write {
                        path: lock_path,
                        source,
                    })
                }
            }
        }
    }
}

fn is_stale(lock_path: &Path) -> bool {
    fs::metadata(lock_path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age >= LOCK_STALE_AFTER)
}

impl Drop for ConfigLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.lock_path);
    }
}
