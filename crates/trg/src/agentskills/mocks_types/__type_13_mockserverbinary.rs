#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The `trg` binary a mock server is spawned by, as a path that means the same thing from
/// any working directory.
///
/// The harness reads the generated `--mcp-config` with its working directory set to the
/// run's workspace and spawns the mock server from there, so a relative command would be
/// looked up under the workspace and never found. `current_exe` is allowed to hand back a
/// relative path, so the guarantee is taken here rather than hoped for at the one call site
/// that happens to have it today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockServerBinary(pub(super) PathBuf);

impl MockServerBinary {
    /// The running `trg` binary, resolved through the filesystem so that neither a relative
    /// invocation nor a symlinked one reaches the config document.
    pub fn locate() -> Result<Self, MocksError> {
        let invoked = std::env::current_exe().map_err(|source| MocksError::UnlocatableBinary { source })?;
        let resolved = fs::canonicalize(invoked).map_err(|source| MocksError::UnlocatableBinary { source })?;
        Self::at(resolved)
    }

    pub fn at(path: impl Into<PathBuf>) -> Result<Self, MocksError> {
        let path = path.into();
        match path.is_absolute() {
            true => Ok(Self(path)),
            false => Err(MocksError::RelativeMockServerBinary { path }),
        }
    }

    pub(super) fn as_path(&self) -> &Path {
        &self.0
    }
}
