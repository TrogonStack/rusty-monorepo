use std::path::{Path, PathBuf};

use super::constants::{CONFIG_FILE_NAME, PROJECT_CONFIG_DIR};

/// The directory a project's own config and skills belong to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRoot {
    path: PathBuf,
}

impl ProjectRoot {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The nearest ancestor of `cwd` holding `.config/trg/`, else the nearest
    /// one under git, else `cwd` itself. The global config directory is never
    /// mistaken for a project's: with `$HOME/.config/trg` in place, every
    /// directory under home would otherwise be rooted at home.
    pub fn discover(cwd: &Path, global_config: &Path) -> Self {
        let global_dir = global_config.parent().and_then(|dir| std::fs::canonicalize(dir).ok());
        let configured = cwd.ancestors().find(|ancestor| {
            let dir = ancestor.join(PROJECT_CONFIG_DIR);
            dir.is_dir() && !is_same_dir(&dir, global_dir.as_deref())
        });
        let found = configured.or_else(|| cwd.ancestors().find(|ancestor| ancestor.join(".git").exists()));
        Self::new(found.unwrap_or(cwd).to_path_buf())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn config_file(&self) -> PathBuf {
        self.path.join(PROJECT_CONFIG_DIR).join(CONFIG_FILE_NAME)
    }
}

fn is_same_dir(candidate: &Path, other: Option<&Path>) -> bool {
    let Some(other) = other else { return false };
    std::fs::canonicalize(candidate).is_ok_and(|resolved| resolved == other)
}
