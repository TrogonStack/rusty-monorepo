#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where a skill directory sits relative to the tree the operator invoked `trg` from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillOrigin {
    /// Inside the operator's own working tree, which is the tree they chose by running
    /// here.
    Own,
    /// Anywhere else, so its author is somebody other than whoever is running this.
    Foreign,
}

impl SkillOrigin {
    pub fn of(skill_dir: &Path, working_dir: &Path) -> Self {
        match WorkingTree::parse(working_dir) {
            Ok(tree) if tree.holds(skill_dir) => Self::Own,
            _ => Self::Foreign,
        }
    }

    pub fn needs_trust(self) -> bool {
        matches!(self, Self::Foreign)
    }
}
