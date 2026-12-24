#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where the run that produced a transcript staged its own skill.
///
/// `STAGED_SKILL_DIRS` says where a run could stage a skill, not where this one
/// did, so reading a named path against all of them credits an arm that merely
/// looked at `skills/` with reaching for a skill it was never given, and the arm
/// that loses its reading is the control the comparison rests on. The run knows
/// what it staged, so it records it and each reader judges a path against that.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum StagedSkill {
    /// A transcript from before a run recorded what it staged, which can only be
    /// read against every directory a run stages at.
    #[default]
    Unrecorded,
    /// The arm that runs without a skill, so no path it named is this run's.
    Nothing,
    At {
        directory: StagedSkillDir,
        #[serde(default, skip_serializing_if = "StagedSkillName::is_unrecorded")]
        name: StagedSkillName,
        /// The copy staged where the harness discovers skills, read as the same skill.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native: Option<StagedSkillDir>,
    },
}

impl StagedSkill {
    pub(super) fn named_by(&self, token: &str) -> bool {
        match self {
            Self::Unrecorded => STAGED_SKILL_DIRS.iter().any(|directory| token.contains(directory)),
            Self::Nothing => false,
            Self::At { directory, native, .. } => {
                token.contains(directory.as_str()) || native.as_ref().is_some_and(|dir| token.contains(dir.as_str()))
            }
        }
    }

    /// Is this workspace-relative path inside the skill this run staged?
    ///
    /// A transcript from before a run recorded its staging cannot say which
    /// directory it used, so it answers for all of them: crediting an agent
    /// with a file the harness may have planted is the error worth avoiding.
    pub fn planted(&self, relative: &str) -> bool {
        match self {
            Self::Unrecorded => STAGED_SKILL_DIRS
                .iter()
                .any(|directory| relative.starts_with(directory)),
            Self::Nothing => false,
            Self::At { directory, native, .. } => {
                relative.starts_with(directory.as_str())
                    || native.as_ref().is_some_and(|dir| relative.starts_with(dir.as_str()))
            }
        }
    }

    pub(super) fn is_unrecorded(&self) -> bool {
        matches!(self, Self::Unrecorded)
    }

    pub(super) fn stages_nothing(&self) -> bool {
        matches!(self, Self::Nothing)
    }

    pub(super) fn recorded_name(&self) -> Option<&SkillName> {
        match self {
            Self::Unrecorded | Self::Nothing => None,
            Self::At { name, .. } => name.recorded(),
        }
    }
}
