#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One companion's source directory and the workspace directory it is staged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedCompanion {
    pub(super) source: PathBuf,
    pub(super) directory: StagedSkillDir,
}

impl StagedCompanion {
    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn directory(&self) -> &StagedSkillDir {
        &self.directory
    }
}
