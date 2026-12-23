mod constants;
use constants::CURRENT_VERSION;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::dismissed_prompts::DismissedPrompts;
use super::error::LockError;
use super::global_lock_entry::GlobalLockEntry;
use super::js_json::{js_number_text, stringify_lock};
use super::scope::{self, Scope};

/// The global `.skill-lock.json` that this tool shares with the upstream CLI, byte for byte.
///
/// Skill keys are kept as the file has them: another tool owns the file and may key entries
/// by names this tool would not produce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalLock {
    version: u32,
    pub skills: BTreeMap<String, GlobalLockEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed: Option<DismissedPrompts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_selected_agents: Option<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "scope::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub last_selected_scope: Option<Scope>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

impl Default for GlobalLock {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            skills: BTreeMap::new(),
            dismissed: Some(DismissedPrompts::default()),
            last_selected_agents: None,
            last_selected_scope: None,
            other: Map::new(),
        }
    }
}

impl GlobalLock {
    pub fn version(&self) -> u32 {
        self.version
    }

    /// A missing file is an empty lock; a file that does not parse is an error rather than an empty lock,
    /// because writing over it would drop every entry.
    pub fn read(path: &Path) -> Result<Self, LockError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(path, &text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(LockError::io(path, error)),
        }
    }

    /// Locks older than version 3 have no folder hash and may carry a retired `contentHash`.
    /// Both are repaired in memory only; nothing is written back until the lock changes.
    pub fn parse(path: &Path, text: &str) -> Result<Self, LockError> {
        let invalid = |reason: String| LockError::invalid(path, reason);
        let mut value: Value = serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;

        let version = value.get("version").and_then(Value::as_f64);
        let Some((version, skills)) = version.zip(value.get_mut("skills").and_then(Value::as_object_mut)) else {
            return Err(invalid(
                "expected an object with \"version\" and \"skills\"".to_string(),
            ));
        };
        if version.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&version) {
            return Err(invalid(format!("unsupported lock version {}", js_number_text(version))));
        }
        let version = version as u32;
        let stored_version = version;

        for (name, entry) in skills.iter_mut() {
            let Some(entry) = entry.as_object_mut() else {
                let shown: String = name.chars().filter(|c| !c.is_control()).collect();
                return Err(invalid(format!("skill entry \"{shown}\" is not an object")));
            };
            if version < CURRENT_VERSION {
                if !entry.get("skillFolderHash").is_some_and(Value::is_string) {
                    entry.insert("skillFolderHash".to_string(), Value::String(String::new()));
                }
                entry.remove("contentHash");
            }
        }

        value["version"] = Value::from(stored_version);
        let mut lock: Self = serde_json::from_value(value).map_err(|error| invalid(error.to_string()))?;
        lock.version = lock.version.max(CURRENT_VERSION);
        Ok(lock)
    }

    pub fn to_json(&self) -> String {
        stringify_lock(&serde_json::to_value(self).expect("a global lock serializes to JSON"))
    }
}

#[cfg(test)]
#[path = "global_lock_tests.rs"]
mod tests;
