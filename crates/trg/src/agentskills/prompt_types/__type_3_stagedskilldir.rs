#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The workspace-relative directory a run's skill is staged in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct StagedSkillDir(pub(super) String);

impl StagedSkillDir {
    /// Where this run's skill belongs, or `None` for the arm that has no skill.
    pub fn for_run(scenario: ScenarioKind, disclosure: SkillDisclosure, skill_name: &str) -> Option<Self> {
        let link = match (scenario, disclosure) {
            (ScenarioKind::WithoutSkill, _) => return None,
            (_, SkillDisclosure::Unannounced) => return Some(Self::companion(skill_name)),
            (ScenarioKind::WithSkill, SkillDisclosure::Announced) => SKILL_LINK_WITH.to_string(),
            (ScenarioKind::OldSkill, SkillDisclosure::Announced) => SKILL_LINK_OLD.to_string(),
        };
        Some(Self(link))
    }

    /// A second copy of an announced skill, where a harness that finds skills by
    /// name looks for them, so its own skill tool resolves the name the prompt gives.
    pub fn native(root: &str, skill_name: &str) -> Self {
        Self(format!("{root}{}/", directory_segment(skill_name)))
    }

    /// Where a skill staged only to be passed over goes.
    ///
    /// The same shared parent an unannounced skill uses, so a listing reports the skill
    /// under test and its distractors as peers and no prompt has to change to mention them.
    pub fn companion(skill_name: &str) -> Self {
        Self(format!("{SKILL_DIR_UNANNOUNCED}{}/", directory_segment(skill_name)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
