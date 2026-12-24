mod constants;
pub use constants::{PROMPT_CONTRACT_VERSION, SKILL_DIR_UNANNOUNCED, SKILL_LINK_OLD, SKILL_LINK_WITH};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::errors::SkillError;
use super::evals::{EvalCase, SkillDisclosure};
use super::models::SkillProperties;
use super::outputs::EVAL_ARTIFACT_CONSTRAINTS;
use super::parser::skill_summary_from_content;
use super::report::ScenarioKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptText(pub String);

impl PromptText {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

#[path = "prompt_types/__type_1_skillname.rs"]
mod __type_1_skillname;
pub use self::__type_1_skillname::SkillName;

#[path = "prompt_types/__type_2_skillsummary.rs"]
mod __type_2_skillsummary;
pub use self::__type_2_skillsummary::SkillSummary;

#[path = "prompt_types/__type_3_stagedskilldir.rs"]
mod __type_3_stagedskilldir;
pub use self::__type_3_stagedskilldir::StagedSkillDir;

/// A skill name is free text, and this has to be one directory inside the
/// workspace, so anything that is not a name character becomes a separator.
fn directory_segment(skill_name: &str) -> String {
    let mut segment = String::new();
    for ch in skill_name.chars() {
        let ch = if ch.is_ascii_alphanumeric() || ch == '_' {
            ch
        } else {
            '-'
        };
        if ch == '-' && (segment.is_empty() || segment.ends_with('-')) {
            continue;
        }
        segment.push(ch);
    }
    let trimmed = segment.trim_end_matches('-');
    if trimmed.is_empty() {
        "skill".to_string()
    } else {
        trimmed.to_string()
    }
}

#[path = "prompt_types/__type_4_evalpromptinput.rs"]
mod __type_4_evalpromptinput;
pub use self::__type_4_evalpromptinput::EvalPromptInput;

pub fn build_eval_prompt(input: EvalPromptInput<'_>) -> Result<PromptText, SkillError> {
    let mut sections = vec![input.eval.prompt.as_str().to_string()];

    if !input.eval.files.is_empty() {
        let mut files = String::from("Input files:");
        for relative in &input.eval.files {
            files.push('\n');
            files.push_str("- ");
            files.push_str(relative.as_str());
        }
        sections.push(files);
    }

    if !matches!(input.scenario, ScenarioKind::WithoutSkill) {
        let skill_md = input.skill_md.ok_or(SkillError::MissingFrontmatter)?;
        let summary = SkillSummary::from_skill_md(skill_md)?;
        let disclosure = input.eval.skill_disclosure;
        let announced = StagedSkillDir::for_run(input.scenario, disclosure, &summary.name)
            .filter(|_| disclosure.announces_the_skill());
        if let Some(staged) = announced {
            sections.push(format!(
                "Skill available at: {}\n{}",
                staged.as_str(),
                summary.format_block()
            ));
        }
    }

    sections.push(EVAL_ARTIFACT_CONSTRAINTS.to_string());
    Ok(PromptText(sections.join("\n\n")))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[path = "prompt_types/__type_5_skillwithlocation.rs"]
mod __type_5_skillwithlocation;
pub use self::__type_5_skillwithlocation::SkillWithLocation;

#[cfg(test)]
pub fn to_prompt(skills: &[SkillProperties]) -> String {
    to_prompt_with_location(
        &skills
            .iter()
            .map(|p| SkillWithLocation {
                properties: p.clone(),
                location: None,
            })
            .collect::<Vec<_>>(),
    )
}

pub fn to_prompt_with_location(skills: &[SkillWithLocation]) -> String {
    let mut lines = vec!["<available_skills>".to_string()];

    for skill in skills {
        lines.push("<skill>".to_string());
        lines.push("<name>".to_string());
        lines.push(html_escape(&skill.properties.name));
        lines.push("</name>".to_string());
        lines.push("<description>".to_string());
        lines.push(html_escape(&skill.properties.description));
        lines.push("</description>".to_string());

        if let Some(ref location) = skill.location {
            lines.push("<location>".to_string());
            lines.push(html_escape(location));
            lines.push("</location>".to_string());
        }

        lines.push("</skill>".to_string());
    }

    lines.push("</available_skills>".to_string());
    lines.join("\n")
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
