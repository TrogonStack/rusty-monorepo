use std::path::Path;

use super::agent_names::closest_known_agents;
use super::audit_exclusion::AuditExclusion;
use super::choice::Choice;
use super::config_scope::ConfigScope;
use super::constants;
use super::duplicate_policy::DuplicatePolicy;
use super::exclude_pattern::ExcludePattern;
use super::gitignore_mode::GitignoreMode;
use super::install_mode::InstallMode;
use super::install_scope::InstallScope;
use super::key::ConfigKey;
use super::max_index_size::MaxIndexSize;
use super::submodule_policy::SubmodulePolicy;
use super::suggest::closest;
use super::symlink_policy::SymlinkPolicy;
use super::warning::ConfigWarning;
use crate::agentskills::agent_registry::agent_id::AgentId;

/// What one config file says about skills. Every setting is optional because a
/// file only states what it wants to change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsLayer {
    pub scope: Option<InstallScope>,
    pub mode: Option<InstallMode>,
    pub lockfile: Option<bool>,
    pub gitignore: Option<GitignoreMode>,
    pub audit_enabled: Option<bool>,
    pub audit_exclude: Option<Vec<AuditExclusion>>,
    pub full_depth: Option<bool>,
    pub include_internal: Option<bool>,
    pub exclude: Option<Vec<ExcludePattern>>,
    pub duplicates: Option<DuplicatePolicy>,
    pub symlinks: Option<SymlinkPolicy>,
    pub git_submodules: Option<SubmodulePolicy>,
    pub agents_include: Option<Vec<AgentId>>,
    pub agents_exclude: Option<Vec<AgentId>>,
    pub agents_default: Option<Vec<AgentId>>,
    pub well_known_max_index_size: Option<MaxIndexSize>,
}

impl SettingsLayer {
    /// Reads the `[skills]` table of one file. A project file may not set the
    /// global-only keys; those, unknown keys and bad values are reported and
    /// skipped rather than failing the whole file.
    pub fn parse(table: &toml::Table, scope: ConfigScope, path: &Path) -> (Self, Vec<ConfigWarning>) {
        let mut parser = Parser {
            scope,
            path,
            layer: Self::default(),
            warnings: Vec::new(),
        };
        parser.run(table);
        (parser.layer, parser.warnings)
    }

    pub fn defines(&self, key: ConfigKey) -> bool {
        match key {
            ConfigKey::Scope => self.scope.is_some(),
            ConfigKey::Mode => self.mode.is_some(),
            ConfigKey::Lockfile => self.lockfile.is_some(),
            ConfigKey::Gitignore => self.gitignore.is_some(),
            ConfigKey::Audit => self.audit_enabled.is_some() || self.audit_exclude.is_some(),
            ConfigKey::AuditEnabled => self.audit_enabled.is_some(),
            ConfigKey::AuditExclude => self.audit_exclude.is_some(),
            ConfigKey::FullDepth => self.full_depth.is_some(),
            ConfigKey::IncludeInternal => self.include_internal.is_some(),
            ConfigKey::Exclude => self.exclude.is_some(),
            ConfigKey::Duplicates => self.duplicates.is_some(),
            ConfigKey::Symlinks => self.symlinks.is_some(),
            ConfigKey::GitSubmodules => self.git_submodules.is_some(),
            ConfigKey::AgentsInclude => self.agents_include.is_some(),
            ConfigKey::AgentsExclude => self.agents_exclude.is_some(),
            ConfigKey::AgentsDefault => self.agents_default.is_some(),
            ConfigKey::WellKnownMaxIndexSize => self.well_known_max_index_size.is_some(),
        }
    }
}

struct Parser<'a> {
    scope: ConfigScope,
    path: &'a Path,
    layer: SettingsLayer,
    warnings: Vec<ConfigWarning>,
}

impl Parser<'_> {
    fn run(&mut self, table: &toml::Table) {
        for (name, value) in table {
            if !constants::TOP_LEVEL.contains(&name.as_str()) {
                self.unknown(name, &constants::TOP_LEVEL);
                continue;
            }
            let global_only = matches!(name.as_str(), "scope" | "audit" | "git");
            if global_only && self.scope == ConfigScope::Local {
                self.warnings.push(ConfigWarning::LocalKeyIgnored {
                    path: self.path.to_path_buf(),
                    key: name.clone(),
                });
                continue;
            }
            match name.as_str() {
                "scope" => self.layer.scope = self.choice(ConfigKey::Scope, value),
                "mode" => self.layer.mode = self.choice(ConfigKey::Mode, value),
                "lockfile" => self.layer.lockfile = self.boolean(ConfigKey::Lockfile, value),
                "gitignore" => self.layer.gitignore = self.gitignore(value),
                "full_depth" => self.layer.full_depth = self.boolean(ConfigKey::FullDepth, value),
                "include_internal" => self.layer.include_internal = self.boolean(ConfigKey::IncludeInternal, value),
                "exclude" => self.layer.exclude = self.patterns(ConfigKey::Exclude, value),
                "duplicates" => self.layer.duplicates = self.choice(ConfigKey::Duplicates, value),
                "symlinks" => self.layer.symlinks = self.choice(ConfigKey::Symlinks, value),
                "audit" => self.audit(value),
                "git" => self.git(value),
                "agents" => self.agents(value),
                _ => self.well_known(value),
            }
        }
    }

    fn audit(&mut self, value: &toml::Value) {
        match value {
            toml::Value::Boolean(enabled) => self.layer.audit_enabled = Some(*enabled),
            toml::Value::Table(table) => {
                for (name, value) in table {
                    match name.as_str() {
                        "enabled" => self.layer.audit_enabled = self.boolean(ConfigKey::AuditEnabled, value),
                        "exclude" => {
                            self.layer.audit_exclude = self
                                .strings(ConfigKey::AuditExclude, value)
                                .map(|items| items.iter().filter_map(|item| AuditExclusion::parse(item)).collect());
                        }
                        other => self.unknown(&format!("audit.{other}"), &["audit.enabled", "audit.exclude"]),
                    }
                }
            }
            _ => self.invalid(ConfigKey::Audit.name(), ConfigKey::Audit.expected()),
        }
    }

    fn git(&mut self, value: &toml::Value) {
        let Some(table) = self.table("git", "a table with submodules", value) else {
            return;
        };
        for (name, value) in table {
            match name.as_str() {
                "submodules" => self.layer.git_submodules = self.choice(ConfigKey::GitSubmodules, value),
                other => self.unknown(&format!("git.{other}"), &["git.submodules"]),
            }
        }
    }

    fn agents(&mut self, value: &toml::Value) {
        let Some(table) = self.table("agents", "a table with include, exclude, and default", value) else {
            return;
        };
        for (name, value) in table {
            match name.as_str() {
                "include" => self.layer.agents_include = self.agent_list(ConfigKey::AgentsInclude, value),
                "exclude" => self.layer.agents_exclude = self.agent_list(ConfigKey::AgentsExclude, value),
                "default" => self.layer.agents_default = self.agent_list(ConfigKey::AgentsDefault, value),
                other => self.unknown(
                    &format!("agents.{other}"),
                    &["agents.include", "agents.exclude", "agents.default"],
                ),
            }
        }
    }

    fn well_known(&mut self, value: &toml::Value) {
        let Some(table) = self.table("well_known", "a table with max_index_size", value) else {
            return;
        };
        for (name, value) in table {
            match name.as_str() {
                "max_index_size" => {
                    let key = ConfigKey::WellKnownMaxIndexSize;
                    self.layer.well_known_max_index_size = MaxIndexSize::from_toml(value);
                    if self.layer.well_known_max_index_size.is_none() {
                        self.invalid(key.name(), key.expected());
                    }
                }
                other => self.unknown(&format!("well_known.{other}"), &["well_known.max_index_size"]),
            }
        }
    }

    fn table<'v>(&mut self, key: &str, expected: &str, value: &'v toml::Value) -> Option<&'v toml::Table> {
        let table = value.as_table();
        if table.is_none() {
            self.invalid(key, expected.to_string());
        }
        table
    }

    fn choice<C: Choice>(&mut self, key: ConfigKey, value: &toml::Value) -> Option<C> {
        let parsed = value.as_str().and_then(C::parse);
        if parsed.is_none() {
            self.invalid(key.name(), key.expected());
        }
        parsed
    }

    fn boolean(&mut self, key: ConfigKey, value: &toml::Value) -> Option<bool> {
        let parsed = value.as_bool();
        if parsed.is_none() {
            self.invalid(key.name(), key.expected());
        }
        parsed
    }

    fn gitignore(&mut self, value: &toml::Value) -> Option<GitignoreMode> {
        let parsed = GitignoreMode::from_toml(value);
        if parsed.is_none() {
            self.invalid(ConfigKey::Gitignore.name(), ConfigKey::Gitignore.expected());
        }
        parsed
    }

    fn strings(&mut self, key: ConfigKey, value: &toml::Value) -> Option<Vec<String>> {
        let items: Option<Vec<String>> = value.as_array().and_then(|array| {
            array
                .iter()
                .map(|item| item.as_str().map(str::trim).filter(|text| !text.is_empty()))
                .map(|item| item.map(str::to_string))
                .collect()
        });
        if items.is_none() {
            self.invalid(key.name(), key.expected());
        }
        items
    }

    fn patterns(&mut self, key: ConfigKey, value: &toml::Value) -> Option<Vec<ExcludePattern>> {
        let items = self.strings(key, value)?;
        Some(items.iter().filter_map(|item| ExcludePattern::parse(item)).collect())
    }

    fn agent_list(&mut self, key: ConfigKey, value: &toml::Value) -> Option<Vec<AgentId>> {
        let items = self.strings(key, value)?;
        let mut agents: Vec<AgentId> = Vec::new();
        let mut invalid: Vec<String> = Vec::new();
        for item in &items {
            match AgentId::from_slug(item) {
                Some(agent) if !agents.contains(&agent) => agents.push(agent),
                Some(_) => {}
                None => invalid.push(item.clone()),
            }
        }
        if invalid.is_empty() {
            return Some(agents);
        }
        let mut suggestions: Vec<String> = Vec::new();
        for id in &invalid {
            for suggestion in closest_known_agents(id) {
                if !suggestions.iter().any(|existing| existing == suggestion) {
                    suggestions.push(suggestion.to_string());
                }
            }
        }
        self.warnings.push(ConfigWarning::InvalidAgents {
            path: self.path.to_path_buf(),
            key: key.name().to_string(),
            invalid,
            suggestions,
        });
        None
    }

    fn invalid(&mut self, key: &str, expected: String) {
        self.warnings.push(ConfigWarning::InvalidValue {
            path: self.path.to_path_buf(),
            key: key.to_string(),
            expected,
        });
    }

    fn unknown(&mut self, key: &str, candidates: &[&str]) {
        let suggestions = closest(key, candidates).into_iter().map(str::to_string).collect();
        self.warnings.push(ConfigWarning::UnknownKey {
            path: self.path.to_path_buf(),
            key: key.to_string(),
            suggestions,
        });
    }
}
