use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum LockError {
    #[error("{path}: {source}", path = path.display())]
    Io { path: PathBuf, source: std::io::Error },

    #[error("Invalid {path}: {reason}. Fix or delete the file, then retry.", path = path.display())]
    Invalid { path: PathBuf, reason: String },

    #[error(
        "Timed out waiting for {path}: another trg process is updating the skill lock. If none is running, delete the file, then retry.",
        path = path.display()
    )]
    Busy { path: PathBuf },

    #[error(
        "Timed out waiting for {path}: another trg process is updating trg.lock. If none is running, delete the file, then retry.",
        path = path.display()
    )]
    LocalBusy { path: PathBuf },
}

impl LockError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub fn into_local(self) -> Self {
        match self {
            Self::Busy { path } => Self::LocalBusy { path },
            other => other,
        }
    }

    pub fn invalid(path: impl Into<PathBuf>, reason: impl Into<String>) -> Self {
        Self::Invalid {
            path: path.into(),
            reason: reason.into(),
        }
    }
}
