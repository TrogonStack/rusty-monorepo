#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether a case's prompt names the skill that is staged for it.
///
/// A prompt that names the skill asks how well a run uses a skill it has already
/// been handed. It cannot also ask whether the skill's own description wins the
/// run's routing decision, because the prompt made that decision for the run.
/// Those are two different questions, so a case has to say which one it asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkillDisclosure {
    /// Name the skill, the directory it is staged in, and its description.
    #[default]
    Announced,
    /// Stage the skill where a listing of the workspace shows it and say nothing
    /// about it, so both arms of a comparison get the same prompt and a run has
    /// to reach for the skill on its own.
    Unannounced,
}

impl SkillDisclosure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Announced => "announced",
            Self::Unannounced => "unannounced",
        }
    }

    pub fn announces_the_skill(self) -> bool {
        matches!(self, Self::Announced)
    }
}
