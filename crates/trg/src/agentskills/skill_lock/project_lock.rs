mod constants;
pub use constants::PROJECT_LOCK_FILE;
use constants::{GENERATED_HEADER, INSTALL_DIR};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::Item;

use super::atomic_write::write_file_atomic;
use super::clone_roots::CloneRoots;
use super::content_hash::ContentHash;
use super::error::LockError;
use super::file_mutex::with_file_lock;
use super::project_lock_entry::ProjectLockEntry;
use super::project_lock_version::ProjectLockVersion;
use super::skill_name::SkillName;
use super::skill_status::SkillStatus;

/// The skills a project has installed, in `.config/trg/trg.lock`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectLock {
    version: ProjectLockVersion,
    #[serde(default)]
    skills: BTreeMap<SkillName, ProjectLockEntry>,
}

impl ProjectLock {
    pub fn skills(&self) -> &BTreeMap<SkillName, ProjectLockEntry> {
        &self.skills
    }

    pub fn get(&self, name: &SkillName) -> Option<&ProjectLockEntry> {
        self.skills.get(name)
    }

    pub fn insert(&mut self, name: SkillName, entry: ProjectLockEntry) -> Option<ProjectLockEntry> {
        self.skills.insert(name, entry)
    }

    pub fn remove(&mut self, name: &SkillName) -> Option<ProjectLockEntry> {
        self.skills.remove(name)
    }

    /// Where a skill of this name is installed under a project `root`.
    pub fn installed_dir(root: &Path, name: &SkillName) -> PathBuf {
        INSTALL_DIR
            .iter()
            .fold(root.to_path_buf(), |dir, part| dir.join(part))
            .join(name.as_str())
    }

    /// The reason `computed_hash` or `version` differs from the lock, if it does.
    pub fn change_reason(
        &self,
        name: &SkillName,
        computed_hash: Option<&ContentHash>,
        version: Option<&str>,
    ) -> Option<String> {
        let Some(locked) = self.skills.get(name) else {
            return Some(format!("{name} is not in {PROJECT_LOCK_FILE}"));
        };
        let Some(locked_hash) = &locked.computed_hash else {
            return Some(format!(
                "{name} has no content hash in {PROJECT_LOCK_FILE} (migrated from version 1, and the installed skill was missing or did not match)"
            ));
        };
        if Some(locked_hash) != computed_hash {
            return Some(format!("{name} has changed since {PROJECT_LOCK_FILE} was written"));
        }
        if locked.version.as_deref() != version {
            return Some(format!(
                "{name} comes from version {}, {PROJECT_LOCK_FILE} has {}",
                version.unwrap_or("unknown"),
                locked.version.as_deref().unwrap_or("unknown")
            ));
        }
        None
    }

    /// The failure a frozen install reports when `changes` are what [`Self::change_reason`] found.
    pub fn frozen_error(changes: &[String]) -> String {
        let mut lines = vec![format!(
            "Cannot install with --frozen-lockfile because {PROJECT_LOCK_FILE} is not up to date:"
        )];
        lines.extend(changes.iter().map(|change| format!("  {change}")));
        lines.push("Run again with --no-frozen-lockfile to update it.".to_string());
        lines.join("\n")
    }

    /// Status of every locked skill and every installed one, under the project `root`'s install directory.
    pub fn statuses(
        &self,
        root: &Path,
        installed: &BTreeSet<SkillName>,
        clones: &CloneRoots,
    ) -> BTreeMap<SkillName, SkillStatus> {
        let mut statuses = BTreeMap::new();
        for (name, entry) in &self.skills {
            let status = if installed.contains(name) {
                let dir = Self::installed_dir(root, name);
                SkillStatus::of_installed(&dir, entry.computed_hash.as_ref(), clones)
            } else {
                SkillStatus::Missing
            };
            statuses.insert(name.clone(), status);
        }
        for name in installed {
            statuses.entry(name.clone()).or_insert(SkillStatus::Untracked);
        }
        statuses
    }

    pub fn to_toml(&self) -> String {
        let mut document = toml_edit::ser::to_document(self).expect("a lock serializes to TOML");
        if let Some(item) = document.get_mut("skills") {
            if let Ok(mut skills) = std::mem::take(item).into_table() {
                skills.set_implicit(true);
                for (_, entry) in skills.iter_mut() {
                    if let Ok(table) = std::mem::take(entry).into_table() {
                        *entry = Item::Table(table);
                    }
                }
                *item = Item::Table(skills);
            }
        }
        format!("{GENERATED_HEADER}{document}")
    }

    pub fn from_toml(text: &str) -> Result<Self, toml_edit::de::Error> {
        toml_edit::de::from_str(text)
    }

    /// A missing file is an empty lock; a file that does not parse is an error rather than an empty lock,
    /// because writing over it would drop every entry.
    pub fn read(path: &Path) -> Result<Self, LockError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(LockError::io(path, error)),
        };
        Self::from_toml(&text).map_err(|error| LockError::invalid(path, error.message().to_string()))
    }

    /// Reads, changes and writes the lock at `path` while holding its mutex.
    pub fn update<T>(path: &Path, change: impl FnOnce(&mut Self) -> T) -> Result<T, LockError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| LockError::io(parent, error))?;
        }
        with_file_lock(path, || {
            let mut lock = Self::read(path)?;
            let result = change(&mut lock);
            lock.write(path)?;
            Ok(result)
        })
        .map_err(LockError::into_local)?
    }

    pub fn write(&self, path: &Path) -> Result<(), LockError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| LockError::io(parent, error))?;
        }
        write_file_atomic(path, &self.to_toml()).map_err(|error| LockError::io(path, error))
    }
}

#[cfg(test)]
#[path = "project_lock_tests.rs"]
mod tests;
