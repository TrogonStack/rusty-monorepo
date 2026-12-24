#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Error)]
pub enum CompanionError {
    #[error("companion skill '{declared}' is not a skill directory: {source}")]
    NotASkill {
        declared: String,
        #[source]
        source: super::super::errors::SkillError,
    },
    #[error(
        "companion skills '{first}' and '{second}' both stage as '{directory}', so one would \
         overwrite the other and the run would be handed fewer skills to choose between than \
         the case declares"
    )]
    Collides {
        first: String,
        second: String,
        directory: String,
    },
    #[error(
        "companion skill '{declared}' stages as '{directory}', which is where the skill under \
         test is staged, so it would replace the skill the case is measuring"
    )]
    ShadowsSkillUnderTest { declared: String, directory: String },
}
