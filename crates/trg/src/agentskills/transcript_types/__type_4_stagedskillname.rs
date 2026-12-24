#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a run recorded about the name of the skill it staged.
///
/// A native skill tool call reports the skill it invoked by name, and the name is
/// the only thing in that call that tells this run's skill from one the harness
/// carries of its own. A transcript written before the name was recorded cannot
/// tell them apart, and being unable to say which skill was invoked is not
/// evidence that the wrong one was, so it keeps the reading it was written under.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum StagedSkillName {
    #[default]
    Unrecorded,
    Known {
        name: SkillName,
    },
}

impl StagedSkillName {
    pub fn known(name: SkillName) -> Self {
        Self::Known { name }
    }

    pub(super) fn recorded(&self) -> Option<&SkillName> {
        match self {
            Self::Unrecorded => None,
            Self::Known { name } => Some(name),
        }
    }

    pub(super) fn is_unrecorded(&self) -> bool {
        matches!(self, Self::Unrecorded)
    }
}
