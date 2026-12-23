use std::path::PathBuf;

use super::machine::Machine;
use super::node_path::join;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillsRoot {
    Home(&'static str),
    ConfigHome(&'static str),
    EnvHomeSkills { var: &'static str, fallback: &'static str },
    OpenClaw,
    Hermes,
    Qwen,
    Reasonix,
}

impl SkillsRoot {
    pub fn resolve(&self, machine: &Machine<'_>) -> PathBuf {
        match self {
            Self::Home(relative) => join(machine.home(), relative),
            Self::ConfigHome(relative) => join(&machine.config_home(), relative),
            Self::EnvHomeSkills { var, fallback } => join(&machine.env_home(var, fallback), "skills"),
            Self::OpenClaw => machine.openclaw_skills_dir(),
            Self::Hermes => join(&machine.hermes_home(), "skills"),
            Self::Qwen => join(&machine.qwen_home(), "skills"),
            Self::Reasonix => join(&machine.reasonix_home(), "skills"),
        }
    }
}
