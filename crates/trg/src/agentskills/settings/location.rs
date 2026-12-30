use std::path::{Path, PathBuf};

/// Where the global config lives, and whether the user chose it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlobalConfigLocation {
    /// Named by `--config` or `TRG_CONFIG`: it must exist to be read.
    Explicit(PathBuf),
    /// The default location: it is fine for it not to exist.
    Default(PathBuf),
}

impl GlobalConfigLocation {
    pub fn path(&self) -> &Path {
        match self {
            Self::Explicit(path) | Self::Default(path) => path,
        }
    }

    pub fn is_explicit(&self) -> bool {
        matches!(self, Self::Explicit(_))
    }
}
