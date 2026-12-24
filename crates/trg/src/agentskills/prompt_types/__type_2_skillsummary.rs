#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
}

impl SkillSummary {
    pub fn from_skill_md(skill_md: &str) -> Result<Self, SkillError> {
        let (name, description) = skill_summary_from_content(skill_md)?;
        Ok(Self { name, description })
    }

    pub(super) fn format_block(&self) -> String {
        format!(
            "Skill summary:\nname: {name}\ndescription: {description}",
            name = self.name,
            description = self.description,
        )
    }
}
