use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::config_scope::ConfigScope;
use super::constants::{MAX_CONFIG_FILE_BYTES, SKILLS_TABLE};
use super::error::SettingsError;
use super::layer::SettingsLayer;
use super::location::GlobalConfigLocation;
use super::project_root::ProjectRoot;
use super::warning::ConfigWarning;
use crate::agentskills::skill_lock::file_mutex::with_file_lock;

/// One of the two config files, read and written under the rules of its scope:
/// a project file stays inside its project and holds nothing but `[skills]`.
#[derive(Clone, Debug)]
pub struct ConfigFile {
    scope: ConfigScope,
    path: PathBuf,
    boundary: Option<PathBuf>,
}

impl ConfigFile {
    pub fn local(root: &ProjectRoot) -> Self {
        Self {
            scope: ConfigScope::Local,
            path: root.config_file(),
            boundary: Some(root.path().to_path_buf()),
        }
    }

    pub fn global(location: &GlobalConfigLocation) -> Self {
        Self {
            scope: ConfigScope::Global,
            path: location.path().to_path_buf(),
            boundary: None,
        }
    }

    pub fn scoped(scope: ConfigScope, root: &ProjectRoot, location: &GlobalConfigLocation) -> Self {
        match scope {
            ConfigScope::Local => Self::local(root),
            ConfigScope::Global => Self::global(location),
        }
    }

    pub fn scope(&self) -> ConfigScope {
        self.scope
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    pub fn is_same_file_as(&self, other: &Self) -> bool {
        match (fs::canonicalize(&self.path), fs::canonicalize(&other.path)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }

    /// The file's text, or `None` when there is no such file.
    pub fn read_text(&self) -> Result<Option<String>, SettingsError> {
        let resolved = match fs::canonicalize(&self.path) {
            Ok(resolved) => resolved,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(SettingsError::Unreadable {
                    path: self.path.clone(),
                    source,
                })
            }
        };
        self.check_inside_boundary(&resolved)?;
        let unreadable = |source| SettingsError::Unreadable {
            path: self.path.clone(),
            source,
        };
        let size = fs::metadata(&resolved).map_err(unreadable)?.len();
        if size > MAX_CONFIG_FILE_BYTES {
            return Err(SettingsError::TooLarge(self.path.clone()));
        }
        fs::read_to_string(&resolved).map(Some).map_err(unreadable)
    }

    /// The `[skills]` table, or `None` when there is no file. An absent table
    /// in a present file is an empty one.
    pub fn read_skills_table(&self) -> Result<Option<toml::Table>, SettingsError> {
        let Some(text) = self.read_text()? else {
            return Ok(None);
        };
        let mut root: toml::Table = toml::from_str(&text).map_err(|error| SettingsError::Parse {
            path: self.path.clone(),
            source: Box::new(error),
        })?;
        if self.scope == ConfigScope::Local {
            if let Some(table) = root.keys().find(|name| name.as_str() != SKILLS_TABLE) {
                return Err(SettingsError::ForbiddenTable {
                    path: self.path.clone(),
                    table: table.clone(),
                });
            }
        }
        match root.remove(SKILLS_TABLE) {
            None => Ok(Some(toml::Table::new())),
            Some(toml::Value::Table(table)) => Ok(Some(table)),
            Some(_) => Err(SettingsError::Parse {
                path: self.path.clone(),
                source: "`skills` must be a table".into(),
            }),
        }
    }

    pub fn read_layer(&self) -> Result<Option<(SettingsLayer, Vec<ConfigWarning>)>, SettingsError> {
        Ok(self
            .read_skills_table()?
            .map(|table| SettingsLayer::parse(&table, self.scope, &self.path)))
    }

    /// Runs `body` while no other process is rewriting this file, so two
    /// `config set` calls cannot each read the old text and lose the other's change.
    pub fn locked<T>(&self, body: impl FnOnce() -> Result<T, SettingsError>) -> Result<T, SettingsError> {
        let target = self.write_target()?;
        with_file_lock(&target, body)?
    }

    /// Replaces the file with `text` in one step, so a reader never sees half
    /// of it, and keeps it readable by its owner alone.
    pub fn write(&self, text: &str) -> Result<(), SettingsError> {
        let target = self.write_target()?;
        let write_error = |source| SettingsError::Write {
            path: target.clone(),
            source,
        };
        let mut temp =
            tempfile::NamedTempFile::new_in(target.parent().unwrap_or_else(|| Path::new("."))).map_err(write_error)?;
        temp.write_all(text.as_bytes()).map_err(write_error)?;
        temp.persist(&target).map_err(|error| write_error(error.error))?;
        Ok(())
    }

    fn write_target(&self) -> Result<PathBuf, SettingsError> {
        let target = match fs::canonicalize(&self.path) {
            Ok(resolved) => resolved,
            Err(_) => self.path.clone(),
        };
        let parent = target.parent().unwrap_or_else(|| Path::new("."));
        if let Some(boundary) = &self.boundary {
            let existing = parent.ancestors().find(|ancestor| ancestor.exists()).unwrap_or(parent);
            let existing = fs::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
            let boundary = fs::canonicalize(boundary).unwrap_or_else(|_| boundary.clone());
            if !existing.starts_with(&boundary) {
                return Err(SettingsError::SymlinkOutside(self.path.clone()));
            }
        }
        fs::create_dir_all(parent).map_err(|source| SettingsError::Write {
            path: parent.to_path_buf(),
            source,
        })?;
        Ok(target)
    }

    fn check_inside_boundary(&self, resolved: &Path) -> Result<(), SettingsError> {
        let Some(boundary) = &self.boundary else {
            return Ok(());
        };
        let boundary = fs::canonicalize(boundary).unwrap_or_else(|_| boundary.clone());
        if resolved.starts_with(&boundary) {
            Ok(())
        } else {
            Err(SettingsError::SymlinkOutside(self.path.clone()))
        }
    }
}
