use std::fs;
use std::path::Path;

use super::clone_roots::CloneRoots;
use super::content_hash::ContentHash;
use super::hash_scope::HashScope;
use super::skill_content::{compute_skill_file_hash, compute_skill_folder_hash};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillStatus {
    /// Installed and matching the lock.
    Tracked,
    /// Installed, but the lock has no hash for it or the content no longer matches.
    Modified,
    /// In the lock, not installed.
    Missing,
    /// Installed, with no lock entry.
    Untracked,
}

impl SkillStatus {
    /// Compares an installed skill directory with the hash its lock entry recorded.
    pub fn of_installed(dir: &Path, locked: Option<&ContentHash>, scope: HashScope, clones: &CloneRoots) -> Self {
        if !has_skill_file(dir) {
            return Self::Missing;
        }
        let Some(locked) = locked else { return Self::Modified };
        let current = match scope {
            HashScope::Folder => compute_skill_folder_hash(dir, clones),
            HashScope::SkillFile => compute_skill_file_hash(dir, "SKILL.md"),
        };
        match current {
            Ok(hash) if &hash == locked => Self::Tracked,
            _ => Self::Modified,
        }
    }
}

/// True for `SKILL.md`, or any other casing of it that exists in `dir`.
pub(super) fn has_skill_file(dir: &Path) -> bool {
    if dir.join("SKILL.md").exists() {
        return true;
    }
    let Ok(entries) = fs::read_dir(dir) else { return false };
    entries
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().to_lowercase() == "skill.md" && entry.path().exists())
}
