use std::path::{Path, PathBuf};

use super::agent_id::AgentId;
use super::constants::CANONICAL_SKILLS_DIR;
use super::machine::Machine;
use super::node_path::join;
use super::probe::Probe;
use super::skills_root::SkillsRoot;
use super::skills_scope::SkillsScope;
use super::universal_visibility::UniversalVisibility;

pub struct AgentSpec {
    pub id: AgentId,
    pub slug: &'static str,
    pub display_name: &'static str,
    pub project_skills_dir: &'static str,
    pub global_skills_dir: Option<SkillsRoot>,
    pub legacy_project_dirs: &'static [&'static str],
    pub legacy_global_dirs: &'static [SkillsRoot],
    pub detect: &'static [Probe],
    pub project_markers: Option<&'static [Probe]>,
    pub global_reads_canonical: bool,
    pub universal_visibility: UniversalVisibility,
    pub creates_project_dir_by_default: bool,
    pub use_command: Option<&'static str>,
    pub excluded_from_find_skills: bool,
    pub owns_canonical_dir: bool,
    pub has_subagents: bool,
    pub project_exclusive: bool,
    pub supports_flat_markdown_skill: bool,
}

impl AgentSpec {
    pub const fn new(
        id: AgentId,
        slug: &'static str,
        display_name: &'static str,
        project_skills_dir: &'static str,
    ) -> Self {
        Self {
            id,
            slug,
            display_name,
            project_skills_dir,
            global_skills_dir: None,
            legacy_project_dirs: &[],
            legacy_global_dirs: &[],
            detect: &[],
            project_markers: None,
            global_reads_canonical: true,
            universal_visibility: UniversalVisibility::Prompted,
            creates_project_dir_by_default: false,
            use_command: None,
            excluded_from_find_skills: false,
            owns_canonical_dir: false,
            has_subagents: false,
            project_exclusive: false,
            supports_flat_markdown_skill: false,
        }
    }

    pub const fn global(mut self, root: SkillsRoot) -> Self {
        self.global_skills_dir = Some(root);
        self
    }

    pub const fn legacy_project(mut self, dirs: &'static [&'static str]) -> Self {
        self.legacy_project_dirs = dirs;
        self
    }

    pub const fn legacy_global(mut self, roots: &'static [SkillsRoot]) -> Self {
        self.legacy_global_dirs = roots;
        self
    }

    pub const fn detect(mut self, probes: &'static [Probe]) -> Self {
        self.detect = probes;
        self
    }

    pub const fn project_markers(mut self, probes: &'static [Probe]) -> Self {
        self.project_markers = Some(probes);
        self
    }

    pub const fn global_ignores_canonical(mut self) -> Self {
        self.global_reads_canonical = false;
        self
    }

    pub const fn universal_visibility(mut self, visibility: UniversalVisibility) -> Self {
        self.universal_visibility = visibility;
        self
    }

    pub const fn creates_project_dir_by_default(mut self) -> Self {
        self.creates_project_dir_by_default = true;
        self
    }

    pub const fn use_command(mut self, command: &'static str) -> Self {
        self.use_command = Some(command);
        self
    }

    pub const fn excluded_from_find_skills(mut self) -> Self {
        self.excluded_from_find_skills = true;
        self
    }

    pub const fn eve_traits(mut self) -> Self {
        self.owns_canonical_dir = true;
        self.has_subagents = true;
        self.project_exclusive = true;
        self.supports_flat_markdown_skill = true;
        self
    }

    pub fn is_universal(&self) -> bool {
        self.project_skills_dir == CANONICAL_SKILLS_DIR
    }

    pub fn supports_global_install(&self) -> bool {
        self.global_skills_dir.is_some()
    }

    pub fn reads_canonical_globally(&self) -> bool {
        match self.global_skills_dir {
            None => false,
            Some(root) => {
                self.global_reads_canonical && (self.is_universal() || root == SkillsRoot::Home(CANONICAL_SKILLS_DIR))
            }
        }
    }

    pub fn global_dir(&self, machine: &Machine<'_>) -> Option<PathBuf> {
        self.global_skills_dir.map(|root| root.resolve(machine))
    }

    pub fn project_dir(&self, project_root: &Path) -> PathBuf {
        join(project_root, self.project_skills_dir)
    }

    pub fn skills_dir(&self, machine: &Machine<'_>, scope: SkillsScope, project_root: &Path) -> Option<PathBuf> {
        match scope {
            SkillsScope::Project => Some(self.project_dir(project_root)),
            SkillsScope::Global => self.global_dir(machine),
        }
    }

    pub fn is_installed(&self, machine: &Machine<'_>, project_root: &Path) -> bool {
        self.detect.iter().any(|probe| probe.matches(machine, project_root))
    }

    pub fn has_project_marker(&self, machine: &Machine<'_>, project_root: &Path) -> Option<bool> {
        self.project_markers
            .map(|markers| markers.iter().any(|probe| probe.matches(machine, project_root)))
    }

    pub fn base_dir(&self, machine: &Machine<'_>, scope: SkillsScope, project_root: &Path) -> PathBuf {
        let canonical = match scope {
            SkillsScope::Global => self.reads_canonical_globally(),
            SkillsScope::Project => self.is_universal(),
        };
        if canonical {
            return canonical_skills_dir(machine, scope, project_root);
        }
        match scope {
            SkillsScope::Project => self.project_dir(project_root),
            SkillsScope::Global => self
                .global_dir(machine)
                .unwrap_or_else(|| join(machine.home(), self.project_skills_dir)),
        }
    }
}

pub fn canonical_skills_dir(machine: &Machine<'_>, scope: SkillsScope, project_root: &Path) -> PathBuf {
    let base = match scope {
        SkillsScope::Global => machine.home(),
        SkillsScope::Project => project_root,
    };
    join(base, CANONICAL_SKILLS_DIR)
}
