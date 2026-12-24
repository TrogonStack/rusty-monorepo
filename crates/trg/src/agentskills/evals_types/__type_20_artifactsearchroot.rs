#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where verification looks for the companion artifacts of a run.
///
/// `eval grade` writes `grading.json` into the run directory rather than the
/// workspace, because the verdict is about the run and not about the files the
/// agent happened to leave behind. Pointing `verify` at the workspace is the
/// documented habit, so a workspace path widens to its run directory instead of
/// reporting a graded run as ungraded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactSearchRoot(pub(super) PathBuf);

impl ArtifactSearchRoot {
    const WORKSPACE_DIR_NAME: &'static str = "workspace";

    pub fn for_workspace(path: &Path) -> Self {
        if path.file_name().and_then(|name| name.to_str()) == Some(Self::WORKSPACE_DIR_NAME) {
            if let Some(run_dir) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
                return Self(run_dir.to_path_buf());
            }
        }
        Self(path.to_path_buf())
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}
