use serde_json::{Map, Value};

use super::audit_exclusion::AuditExclusion;
use super::choice::Choice;
use super::config_scope::ConfigScope;
use super::duplicate_policy::DuplicatePolicy;
use super::effective_setting::EffectiveSetting;
use super::exclude_pattern::ExcludePattern;
use super::gitignore_mode::GitignoreMode;
use super::install_mode::InstallMode;
use super::install_scope::InstallScope;
use super::key::ConfigKey;
use super::layer::SettingsLayer;
use super::max_index_size::MaxIndexSize;
use super::origin::Origin;
use super::submodule_policy::SubmodulePolicy;
use super::symlink_policy::SymlinkPolicy;
use crate::agentskills::agent_registry::agent_id::AgentId;

/// The skills settings in force: the project file over the global file over
/// the built-in defaults, decided one setting at a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkillsSettings {
    local: Option<SettingsLayer>,
    global: Option<SettingsLayer>,
}

impl SkillsSettings {
    pub fn new(local: Option<SettingsLayer>, global: Option<SettingsLayer>) -> Self {
        Self { local, global }
    }

    pub fn origin(&self, key: ConfigKey) -> Origin {
        if self.local.as_ref().is_some_and(|layer| layer.defines(key)) {
            Origin::File(ConfigScope::Local)
        } else if self.global.as_ref().is_some_and(|layer| layer.defines(key)) {
            Origin::File(ConfigScope::Global)
        } else {
            Origin::Default
        }
    }

    fn pick<T: Clone>(&self, field: impl Fn(&SettingsLayer) -> &Option<T>) -> Option<T> {
        self.local
            .as_ref()
            .and_then(|layer| field(layer).clone())
            .or_else(|| self.global.as_ref().and_then(|layer| field(layer).clone()))
    }

    pub fn scope(&self) -> InstallScope {
        self.pick(|l| &l.scope).unwrap_or(InstallScope::Project)
    }

    pub fn mode(&self) -> InstallMode {
        self.pick(|l| &l.mode).unwrap_or(InstallMode::Auto)
    }

    pub fn lockfile(&self) -> bool {
        self.pick(|l| &l.lockfile).unwrap_or(true)
    }

    pub fn gitignore(&self) -> GitignoreMode {
        self.pick(|l| &l.gitignore).unwrap_or(GitignoreMode::Auto)
    }

    pub fn audit_enabled(&self) -> bool {
        self.pick(|l| &l.audit_enabled).unwrap_or(true)
    }

    pub fn audit_exclude(&self) -> Vec<AuditExclusion> {
        self.pick(|l| &l.audit_exclude).unwrap_or_default()
    }

    pub fn full_depth(&self) -> bool {
        self.pick(|l| &l.full_depth).unwrap_or(false)
    }

    pub fn include_internal(&self) -> bool {
        self.pick(|l| &l.include_internal).unwrap_or(false)
    }

    pub fn exclude(&self) -> Vec<ExcludePattern> {
        self.pick(|l| &l.exclude).unwrap_or_default()
    }

    pub fn duplicates(&self) -> DuplicatePolicy {
        self.pick(|l| &l.duplicates).unwrap_or(DuplicatePolicy::First)
    }

    pub fn symlinks(&self) -> SymlinkPolicy {
        self.pick(|l| &l.symlinks).unwrap_or(SymlinkPolicy::Follow)
    }

    pub fn git_submodules(&self) -> SubmodulePolicy {
        self.pick(|l| &l.git_submodules).unwrap_or(SubmodulePolicy::SameHost)
    }

    pub fn agents_include(&self) -> Vec<AgentId> {
        self.pick(|l| &l.agents_include).unwrap_or_default()
    }

    pub fn agents_exclude(&self) -> Vec<AgentId> {
        self.pick(|l| &l.agents_exclude).unwrap_or_default()
    }

    pub fn agents_default(&self) -> Vec<AgentId> {
        self.pick(|l| &l.agents_default).unwrap_or_default()
    }

    pub fn well_known_max_index_size(&self) -> MaxIndexSize {
        self.pick(|l| &l.well_known_max_index_size).unwrap_or_default()
    }

    pub fn effective(&self, key: ConfigKey) -> EffectiveSetting {
        EffectiveSetting {
            value: self.value(key),
            origin: self.origin(key),
        }
    }

    fn value(&self, key: ConfigKey) -> Value {
        match key {
            ConfigKey::Scope => Value::from(self.scope().name()),
            ConfigKey::Mode => Value::from(self.mode().name()),
            ConfigKey::Lockfile => Value::from(self.lockfile()),
            ConfigKey::Gitignore => self.gitignore().to_json(),
            ConfigKey::Audit => {
                let defined_exclude = self.pick(|l| &l.audit_exclude);
                match defined_exclude {
                    None => Value::from(self.audit_enabled()),
                    Some(_) => {
                        let mut table = Map::new();
                        table.insert("enabled".to_string(), Value::from(self.audit_enabled()));
                        table.insert("exclude".to_string(), self.value(ConfigKey::AuditExclude));
                        Value::Object(table)
                    }
                }
            }
            ConfigKey::AuditEnabled => Value::from(self.audit_enabled()),
            ConfigKey::AuditExclude => strings(self.audit_exclude().iter().map(AuditExclusion::as_str)),
            ConfigKey::FullDepth => Value::from(self.full_depth()),
            ConfigKey::IncludeInternal => Value::from(self.include_internal()),
            ConfigKey::Exclude => strings(self.exclude().iter().map(ExcludePattern::as_str)),
            ConfigKey::Duplicates => Value::from(self.duplicates().name()),
            ConfigKey::Symlinks => Value::from(self.symlinks().name()),
            ConfigKey::GitSubmodules => Value::from(self.git_submodules().name()),
            ConfigKey::AgentsInclude => agent_ids(&self.agents_include()),
            ConfigKey::AgentsExclude => agent_ids(&self.agents_exclude()),
            ConfigKey::AgentsDefault => agent_ids(&self.agents_default()),
            ConfigKey::WellKnownMaxIndexSize => self.well_known_max_index_size().to_json(),
        }
    }
}

fn agent_ids(agents: &[AgentId]) -> Value {
    strings(agents.iter().map(|agent| agent.slug()))
}

fn strings<'a>(items: impl Iterator<Item = &'a str>) -> Value {
    Value::Array(items.map(Value::from).collect())
}
