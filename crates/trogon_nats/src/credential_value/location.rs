use super::{ensure_regular_file, split_scheme, validate_seed, SettingError, SEED_PREFIXES};
use std::path::{Path, PathBuf};

/// A filesystem location written as a bare path or as `file://path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Path(PathBuf),
    Unsupported(String),
}

impl Location {
    /// Returns `None` for an empty value.
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty() {
            return None;
        }
        Some(match split_scheme(raw) {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("file") => Self::Path(PathBuf::from(rest)),
            Some((scheme, _)) => Self::Unsupported(scheme.to_ascii_lowercase()),
            None => Self::Path(PathBuf::from(raw)),
        })
    }

    pub fn path(&self) -> Result<&Path, SettingError> {
        match self {
            Self::Path(path) => Ok(path),
            Self::Unsupported(scheme) => Err(SettingError::UnsupportedScheme(scheme.clone())),
        }
    }

    /// Reads an NKey seed from a plain or decorated seed file (including a
    /// `.creds` file), taking the first line that starts with a seed prefix.
    /// Errors never echo the path, because a mistyped inline seed is read as
    /// a path.
    pub async fn read_seed(&self) -> Result<String, SettingError> {
        let path = self.path()?;
        ensure_regular_file(path).await.map_err(SettingError::SeedFileRead)?;
        let contents = tokio::fs::read_to_string(path)
            .await
            .map_err(SettingError::SeedFileRead)?;
        let seed = contents
            .lines()
            .map(str::trim)
            .find(|line| SEED_PREFIXES.iter().any(|prefix| line.starts_with(prefix)))
            .ok_or(SettingError::NoSeedFound)?;
        validate_seed(seed)?;
        Ok(seed.to_owned())
    }
}
