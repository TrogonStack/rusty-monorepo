use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::agent_id::AgentId;
use super::agent_spec::AgentSpec;
use super::constants::{CANONICAL_SKILLS_DIR, EVE_SUBAGENTS_DIR};
pub use super::constants::{DEFAULT_SELECTED_AGENTS, UNIVERSAL_AGENT};
use super::machine::Machine;
use super::node_path::{join, resolve};
use super::skills_scope::SkillsScope;
use super::table::AGENTS;
use super::universal_visibility::UniversalVisibility;

impl AgentId {
    pub fn spec(self) -> &'static AgentSpec {
        &AGENTS[self as usize]
    }

    pub fn slug(self) -> &'static str {
        self.spec().slug
    }

    pub fn display_name(self) -> &'static str {
        self.spec().display_name
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        AGENTS.iter().find(|spec| spec.slug == slug).map(|spec| spec.id)
    }

    pub fn all() -> impl Iterator<Item = Self> {
        AGENTS.iter().map(|spec| spec.id)
    }
}

fn ids_where(keep: impl Fn(&AgentSpec) -> bool) -> Vec<AgentId> {
    AGENTS.iter().filter(|spec| keep(spec)).map(|spec| spec.id).collect()
}

pub fn universal_agents() -> Vec<AgentId> {
    ids_where(|spec| spec.is_universal() && spec.universal_visibility != UniversalVisibility::Hidden)
}

pub fn visible_universal_agents() -> Vec<AgentId> {
    ids_where(|spec| spec.is_universal() && spec.universal_visibility == UniversalVisibility::Prompted)
}

pub fn non_universal_agents() -> Vec<AgentId> {
    ids_where(|spec| !spec.is_universal())
}

pub fn use_supported_agents() -> Vec<AgentId> {
    ids_where(|spec| spec.use_command.is_some())
}

pub fn subagent_agents() -> Vec<AgentId> {
    ids_where(|spec| spec.has_subagents)
}

pub fn own_canonical_agents() -> Vec<AgentId> {
    ids_where(|spec| spec.owns_canonical_dir)
}

pub fn project_skill_dirs() -> Vec<&'static str> {
    let dirs: BTreeSet<&'static str> = AGENTS
        .iter()
        .flat_map(|spec| std::iter::once(spec.project_skills_dir).chain(spec.legacy_project_dirs.iter().copied()))
        .filter(|dir| *dir != "skills")
        .collect();
    dirs.into_iter().collect()
}

pub fn skills_dir_map(machine: &Machine<'_>, scope: SkillsScope, project_root: &Path) -> Vec<(AgentId, PathBuf)> {
    AGENTS
        .iter()
        .filter_map(|spec| spec.skills_dir(machine, scope, project_root).map(|dir| (spec.id, dir)))
        .collect()
}

pub fn detect_installed(machine: &Machine<'_>, project_root: &Path) -> Vec<AgentId> {
    AGENTS
        .iter()
        .filter(|spec| spec.is_installed(machine, project_root))
        .map(|spec| spec.id)
        .collect()
}

pub fn migratable_legacy_skills_dirs(machine: &Machine<'_>, scope: SkillsScope, project_root: &Path) -> Vec<PathBuf> {
    let cwd = machine.working_dir();
    let mut active: BTreeSet<PathBuf> = BTreeSet::new();
    let mut legacy: BTreeSet<PathBuf> = BTreeSet::new();
    match scope {
        SkillsScope::Global => {
            active.insert(resolve(cwd, &join(machine.home(), CANONICAL_SKILLS_DIR)));
            for spec in &AGENTS {
                if !spec.reads_canonical_globally() {
                    if let Some(dir) = spec.global_dir(machine) {
                        active.insert(resolve(cwd, &dir));
                    }
                }
                for root in spec.legacy_global_dirs {
                    legacy.insert(resolve(cwd, &root.resolve(machine)));
                }
            }
        }
        SkillsScope::Project => {
            active.insert(resolve(cwd, &join(project_root, CANONICAL_SKILLS_DIR)));
            for spec in &AGENTS {
                active.insert(resolve(cwd, &spec.project_dir(project_root)));
                let nested_legacy_dirs = spec.legacy_project_dirs.iter().filter(|dir| **dir != "skills");
                for dir in nested_legacy_dirs {
                    legacy.insert(resolve(cwd, &join(project_root, dir)));
                }
            }
        }
    }
    legacy.difference(&active).cloned().collect()
}

pub fn eve_subagents(machine: &Machine<'_>, project_root: &Path) -> Vec<String> {
    let dir = join(project_root, EVE_SUBAGENTS_DIR);
    if !machine.exists(&dir) {
        return Vec::new();
    }
    let Ok(entries) = machine.fs().read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .iter()
        .filter(|entry| machine.fs().is_dir(entry))
        .filter_map(|entry| entry.file_name().map(|name| name.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
