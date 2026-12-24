#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args)]
#[group(required = true, multiple = false)]
pub struct SkillLocation {
    #[arg(long, help = "Path to the skill directory")]
    pub(super) skill_dir: Option<PathBuf>,

    #[arg(long, help = "Path to the SKILL.md file")]
    pub(super) skill_file: Option<PathBuf>,
}

impl SkillLocation {
    pub fn resolve(&self) -> PathBuf {
        let path = self
            .skill_dir
            .as_deref()
            .or(self.skill_file.as_deref())
            .expect("clap requires one of --skill-dir and --skill-file");
        resolve_skill_path(path)
    }
}
