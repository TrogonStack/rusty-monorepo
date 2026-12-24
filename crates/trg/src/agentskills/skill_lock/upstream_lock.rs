use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;

use super::clone_roots::CloneRoots;
use super::content_hash::ContentHash;
use super::error::LockError;
use super::js_json::js_number_text;
use super::legacy_hash::compute_legacy_skill_folder_hash;
use super::local_source::portable_local_source;
use super::project_lock::ProjectLock;
use super::project_lock_entry::ProjectLockEntry;
use super::skill_content::compute_skill_folder_hash;
use super::skill_name::SkillName;
use super::skill_status::has_skill_file;
use super::source_type::SourceType;
use super::upstream_conversion_error::UpstreamConversionError;
use super::upstream_lock_entry::UpstreamLockEntry;
use super::upstream_lock_version::UpstreamLockVersion;

/// The upstream CLI's project `skills-lock.json`, version 1 or 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpstreamLock {
    version: UpstreamLockVersion,
    skills: BTreeMap<String, UpstreamLockEntry>,
}

impl UpstreamLock {
    pub fn version(&self) -> UpstreamLockVersion {
        self.version
    }

    pub fn skills(&self) -> &BTreeMap<String, UpstreamLockEntry> {
        &self.skills
    }

    /// Reads and migrates a lock; a missing file is an empty lock.
    pub fn read(path: &Path, project_root: &Path, clones: &CloneRoots) -> Result<Self, LockError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    version: UpstreamLockVersion::V2,
                    skills: BTreeMap::new(),
                });
            }
            Err(error) => return Err(LockError::io(path, error)),
        };
        let mut lock = Self::parse(path, &text)?;
        lock.migrate(project_root, clones);
        Ok(lock)
    }

    pub fn parse(path: &Path, text: &str) -> Result<Self, LockError> {
        let invalid = |reason: String| LockError::invalid(path, reason);
        let value: Value = serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
        let Some((version, skills)) = value
            .get("version")
            .and_then(Value::as_f64)
            .zip(value.get("skills").and_then(Value::as_object))
        else {
            return Err(invalid(
                "expected an object with \"version\" and \"skills\"".to_string(),
            ));
        };
        let version = if version == 1.0 {
            UpstreamLockVersion::V1
        } else if version == 2.0 {
            UpstreamLockVersion::V2
        } else {
            return Err(invalid(format!(
                "unsupported lock version {} (expected 2)",
                js_number_text(version)
            )));
        };

        let mut entries = BTreeMap::new();
        for (name, entry) in skills {
            if !entry.is_object() {
                let shown: String = name.chars().filter(|c| !c.is_control()).collect();
                return Err(invalid(format!("skill entry \"{shown}\" is not an object")));
            }
            let parsed = serde_json::from_value::<UpstreamLockEntry>(entry.clone())
                .map_err(|error| invalid(format!("skill entry {name:?}: {error}")))?;
            entries.insert(name.clone(), parsed);
        }
        Ok(Self {
            version,
            skills: entries,
        })
    }

    /// Brings a version 1 lock to version 2.
    ///
    /// A version 1 hash is kept, as a version 2 hash of the installed copy, only while the installed
    /// copy still produces that version 1 hash. Anything else ends up with an empty hash.
    pub fn migrate(&mut self, project_root: &Path, clones: &CloneRoots) {
        if self.version != UpstreamLockVersion::V1 {
            return;
        }
        for (name, entry) in &mut self.skills {
            let dir = ProjectLock::installed_dir(project_root, &SkillName::sanitize(name));
            entry.computed_hash = migrated_hash(&dir, &entry.computed_hash, clones);
        }
        self.version = UpstreamLockVersion::V2;
    }

    pub fn into_project_lock(self, project_root: &Path) -> Result<ProjectLock, UpstreamConversionError> {
        let mut lock = ProjectLock::default();
        let mut origins: BTreeMap<SkillName, String> = BTreeMap::new();
        for (name, entry) in self.skills {
            let key = SkillName::sanitize(&name);
            if let Some(first) = origins.get(&key) {
                return Err(UpstreamConversionError::SameFolder {
                    first: first.clone(),
                    second: name,
                    folder: key,
                });
            }
            let converted = convert_entry(&name, entry, project_root)?;
            origins.insert(key.clone(), name);
            lock.insert(key, converted);
        }
        Ok(lock)
    }
}

fn migrated_hash(dir: &Path, stored: &str, clones: &CloneRoots) -> String {
    if stored.is_empty() || !has_skill_file(dir) {
        return String::new();
    }
    match compute_legacy_skill_folder_hash(dir) {
        Ok(legacy) if legacy.as_str() == stored => {
            compute_skill_folder_hash(dir, clones).map_or_else(|_| String::new(), |hash| hash.to_string())
        }
        _ => String::new(),
    }
}

fn convert_entry(
    name: &str,
    entry: UpstreamLockEntry,
    project_root: &Path,
) -> Result<ProjectLockEntry, UpstreamConversionError> {
    let source_type =
        SourceType::parse(&entry.source_type).ok_or_else(|| UpstreamConversionError::UnknownSourceType {
            name: name.to_string(),
            source_type: entry.source_type.clone(),
        })?;
    let source = if source_type == SourceType::Local {
        portable_local_source(&entry.source, project_root)
    } else {
        entry.source
    };
    let subagents = entry
        .subagents
        .filter(|agents| agents.iter().any(|agent| !agent.is_empty()))
        .unwrap_or_default();
    Ok(ProjectLockEntry {
        source,
        source_type,
        source_url: entry.source_url,
        git_ref: entry.git_ref,
        commit: entry.commit,
        skill_path: entry.skill_path,
        skill_name: entry.skill_name,
        version: entry.version,
        via: entry.via,
        computed_hash: ContentHash::parse(&entry.computed_hash).ok(),
        computed_hash_scope: entry.computed_hash_scope.unwrap_or_default(),
        subagents,
        eve_hash: entry.eve_hash,
        well_known_digest: entry.well_known_digest,
        install_mode: entry.install_mode,
    })
}

#[cfg(test)]
#[path = "upstream_lock_tests.rs"]
mod tests;
