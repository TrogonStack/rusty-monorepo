use super::machine::Machine;
use super::node_path::join;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    Home(&'static str),
    ConfigHome(&'static str),
    Project(&'static str),
    Absolute(&'static str),
    EnvHome { var: &'static str, fallback: &'static str },
    EnvSet(&'static str),
    EnvDir { var: &'static str, child: &'static str },
    HermesHome,
    QwenHome,
    ReasonixHome,
    OpenClawRoot,
    EveProject,
}

impl Probe {
    pub fn matches(&self, machine: &Machine<'_>, project_root: &Path) -> bool {
        match self {
            Self::Home(relative) => machine.exists(&join(machine.home(), relative)),
            Self::ConfigHome(relative) => machine.exists(&join(&machine.config_home(), relative)),
            Self::Project(relative) => machine.exists(&join(project_root, relative)),
            Self::Absolute(path) => machine.exists(Path::new(path)),
            Self::EnvHome { var, fallback } => machine.exists(&machine.env_home(var, fallback)),
            Self::EnvSet(var) => machine.env().non_empty(var).is_some(),
            Self::EnvDir { var, child } => machine
                .env()
                .non_empty(var)
                .is_some_and(|dir| machine.exists(&join(Path::new(&dir), child))),
            Self::HermesHome => machine.exists(&machine.hermes_home()),
            Self::QwenHome => machine.exists(&machine.qwen_home()),
            Self::ReasonixHome => machine.exists(&machine.reasonix_home()),
            Self::OpenClawRoot => machine
                .openclaw_skills_dir()
                .parent()
                .is_some_and(|root| machine.exists(root)),
            Self::EveProject => machine.eve_project_present(project_root),
        }
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
