#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether this pass may run what the directory says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkillTrust {
    #[default]
    Withheld,
    Granted,
}

impl SkillTrust {
    pub fn granted(granted: bool) -> Self {
        match granted {
            true => Self::Granted,
            false => Self::Withheld,
        }
    }

    pub fn is_granted(self) -> bool {
        matches!(self, Self::Granted)
    }
}
