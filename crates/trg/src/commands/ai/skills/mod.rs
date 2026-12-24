mod eval;
mod read_properties;
mod to_prompt;
mod validate;

use std::path::{Path, PathBuf};

use crate::exit_code::ExitCode;
use crate::fs::FileSystem;
use clap::{ArgMatches, Args, FromArgMatches, Subcommand};

pub use eval::EvalArgs;
pub use read_properties::ReadPropertiesArgs;
pub use to_prompt::ToPromptArgs;
pub use validate::ValidateArgs;

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
pub enum SkillsCommands {
    /// Validate a skill
    Validate(ValidateArgs),
    /// Run and verify skill evals
    Eval(EvalArgs),
    /// Read and print skill properties as JSON
    ReadProperties(ReadPropertiesArgs),
    /// Generate <available_skills> XML for agent prompts
    ToPrompt(ToPromptArgs),
}

impl SkillsCommands {
    pub fn handle(self, fs: &impl FileSystem) -> ExitCode {
        match self {
            Self::Validate(args) => args.handle(fs),
            Self::Eval(args) => args.handle(fs),
            Self::ReadProperties(args) => args.handle(fs),
            Self::ToPrompt(args) => args.handle(fs),
        }
    }
}

#[path = "mod_types/__type_1_skilllocation.rs"]
mod __type_1_skilllocation;
pub use self::__type_1_skilllocation::SkillLocation;

#[derive(Args)]
#[group(required = true, multiple = true)]
struct SkillLocationFlags {
    #[arg(long, help = "Path to a skill directory; repeat for each skill")]
    skill_dir: Vec<PathBuf>,

    #[arg(long, help = "Path to a SKILL.md file; repeat for each skill")]
    skill_file: Vec<PathBuf>,
}

#[path = "mod_types/__type_2_skilllocations.rs"]
mod __type_2_skilllocations;
pub use self::__type_2_skilllocations::SkillLocations;

pub fn resolve_skill_path(path: &Path) -> PathBuf {
    let is_skill_md = matches!(path.file_name().and_then(|n| n.to_str()), Some("SKILL.md" | "skill.md"));

    if is_skill_md {
        path.parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests;
