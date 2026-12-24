mod constants;
use constants::LOCK_FILE;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, SecondsFormat, Utc};

use super::atomic_write::write_file_atomic;
use super::error::LockError;
use super::file_mutex::with_file_lock;
use super::global_lock::GlobalLock;
use super::global_lock_entry::GlobalLockEntry;

/// The global lock file, where every change is read, modified and written back under its mutex.
#[derive(Debug, Clone)]
pub struct GlobalLockStore {
    path: PathBuf,
}

impl GlobalLockStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// `$XDG_STATE_HOME/skills/.skill-lock.json` when that is set and not empty, else `~/.agents/.skill-lock.json`.
    pub fn at_default_path(xdg_state_home: Option<&OsStr>, home: &Path) -> Self {
        let path = match xdg_state_home.filter(|dir| !dir.is_empty()) {
            Some(dir) => Path::new(dir).join("skills").join(LOCK_FILE),
            None => home.join(".agents").join(LOCK_FILE),
        };
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn read(&self) -> Result<GlobalLock, LockError> {
        GlobalLock::read(&self.path)
    }

    pub fn update<T>(&self, change: impl FnOnce(&mut GlobalLock) -> T) -> Result<T, LockError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| LockError::io(parent, error))?;
        }
        with_file_lock(&self.path, || {
            let mut lock = GlobalLock::read(&self.path)?;
            let result = change(&mut lock);
            write_file_atomic(&self.path, &lock.to_json()).map_err(|error| LockError::io(&self.path, error))?;
            Ok(result)
        })?
    }

    /// Like [`Self::update`] for preferences, which are not worth failing a command over:
    /// a lock that does not parse is handed back to warn about, and left as it is.
    pub fn update_preferences(&self, change: impl FnOnce(&mut GlobalLock)) -> Result<Option<LockError>, LockError> {
        match self.update(change) {
            Ok(()) => Ok(None),
            Err(error @ LockError::Invalid { .. }) => Ok(Some(error)),
            Err(error) => Err(error),
        }
    }

    /// Records skills as installed at `now`. A skill already in the lock keeps its `installed_at`;
    /// the timestamps on `entries` are replaced.
    pub fn add_skills(&self, entries: Vec<(String, GlobalLockEntry)>, now: DateTime<Utc>) -> Result<(), LockError> {
        if entries.is_empty() {
            return Ok(());
        }
        let stamp = now.to_rfc3339_opts(SecondsFormat::Millis, true);
        self.update(|lock| {
            for (name, mut entry) in entries {
                entry.installed_at = lock
                    .skills
                    .get(&name)
                    .map_or_else(|| stamp.clone(), |existing| existing.installed_at.clone());
                entry.updated_at = stamp.clone();
                lock.skills.insert(name, entry);
            }
        })
    }

    pub fn remove_skill(&self, name: &str) -> Result<bool, LockError> {
        self.update(|lock| lock.skills.remove(name).is_some())
    }
}

#[cfg(test)]
#[path = "global_lock_store_tests.rs"]
mod tests;
