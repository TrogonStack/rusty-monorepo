use std::io;
use std::path::PathBuf;

use super::constants::MAX_CONFIG_FILE_BYTES;
use crate::agentskills::skill_lock::error::LockError;

/// A config file that cannot be read, trusted or written.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("config file not found at {}", .0.display())]
    NotFound(PathBuf),
    #[error("cannot read {}: {source}", path.display())]
    Unreadable { path: PathBuf, source: io::Error },
    #[error("config file exceeds maximum size of {} bytes: {}", MAX_CONFIG_FILE_BYTES, .0.display())]
    TooLarge(PathBuf),
    #[error("invalid config file {}: {source}", path.display())]
    Parse {
        path: PathBuf,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("local config symlink points outside the project directory: {}", .0.display())]
    SymlinkOutside(PathBuf),
    #[error("{} may only contain a [skills] table, found [{table}]", path.display())]
    ForbiddenTable { path: PathBuf, table: String },
    #[error("Config file already exists: {}", .0.display())]
    FileExists(PathBuf),
    #[error(
        "Timed out waiting for {}: another trg process is updating the config file. If none is running, delete the file, then retry.",
        .0.display()
    )]
    LockBusy(PathBuf),
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
}

impl From<LockError> for SettingsError {
    fn from(error: LockError) -> Self {
        match error {
            LockError::Busy { path } | LockError::LocalBusy { path } => Self::LockBusy(path),
            LockError::Io { path, source } => Self::Write { path, source },
            LockError::Invalid { path, reason } => Self::Write {
                path,
                source: io::Error::other(reason),
            },
        }
    }
}

impl SettingsError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) | Self::Unreadable { .. } => "SKILLS_CONFIG_UNREADABLE",
            Self::TooLarge(_) | Self::Parse { .. } | Self::SymlinkOutside(_) | Self::ForbiddenTable { .. } => {
                "SKILLS_CONFIG_PARSE_ERROR"
            }
            Self::FileExists(_) => "SKILLS_CONFIG_FILE_EXISTS",
            Self::LockBusy(_) => "SKILLS_CONFIG_LOCK_BUSY",
            Self::Write { .. } => "SKILLS_CONFIG_WRITE_FAILED",
        }
    }

    pub fn fix(&self) -> Option<&'static str> {
        match self {
            Self::FileExists(_) => Some("Edit it with `trg ai skills config edit` or pass `--force` to overwrite."),
            _ => None,
        }
    }
}
