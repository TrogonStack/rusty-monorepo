#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where a run's harness found its config home, recorded for `env.json`.
///
/// A bare path cannot say whether a run inherited the operator's skills, instructions,
/// and history or was handed a config home made for it, and it cannot say whether the
/// same run on another machine lands in the same place. [`ConfigHomeOrigin`] answers the
/// first, [`ConfigHomeBasis`] the second, which is why this is a type rather than a
/// string a reader has to interpret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedConfigHome {
    pub(super) path: PathBuf,
    pub(super) origin: ConfigHomeOrigin,
    pub(super) basis: ConfigHomeBasis,
}

impl RecordedConfigHome {
    /// `--out-dir` is routinely relative, and a run directory derived from it is relative
    /// in turn, so a config home built underneath it needs resolving rather than
    /// rejecting: a reader of `env.json` cannot resolve a relative path themselves once
    /// the run is over and the working directory that made it meaningful is gone.
    /// [`std::path::absolute`] resolves against the current working directory and
    /// normalizes lexically, so this fails only when that directory cannot be read.
    pub fn new(path: PathBuf, origin: ConfigHomeOrigin, basis: ConfigHomeBasis) -> std::io::Result<Self> {
        let path = std::path::absolute(path)?;
        Ok(Self { path, origin, basis })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn origin(&self) -> ConfigHomeOrigin {
        self.origin
    }

    pub fn basis(&self) -> &ConfigHomeBasis {
        &self.basis
    }
}

impl Serialize for RecordedConfigHome {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        DeclaredConfigHome {
            path: path_string(&self.path),
            origin: self.origin,
            basis: self.basis.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RecordedConfigHome {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let declared = DeclaredConfigHome::deserialize(deserializer)?;
        Self::new(PathBuf::from(declared.path), declared.origin, declared.basis).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for RecordedConfigHome {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        DeclaredConfigHome::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        DeclaredConfigHome::json_schema(generator)
    }
}
