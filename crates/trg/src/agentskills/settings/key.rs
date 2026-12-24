use std::fmt;

use super::choice::Choice;
use super::duplicate_policy::DuplicatePolicy;
use super::gitignore_mode::GitignoreMode;
use super::install_mode::InstallMode;
use super::install_scope::InstallScope;
use super::max_index_size::MaxIndexSize;
use super::submodule_policy::SubmodulePolicy;
use super::symlink_policy::SymlinkPolicy;

/// A setting `trg ai skills config` can read and write, by its dotted name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigKey {
    Scope,
    Mode,
    Lockfile,
    Gitignore,
    Audit,
    AuditEnabled,
    AuditExclude,
    FullDepth,
    IncludeInternal,
    Exclude,
    Duplicates,
    Symlinks,
    GitSubmodules,
    AgentsInclude,
    AgentsExclude,
    AgentsDefault,
    WellKnownMaxIndexSize,
}

impl ConfigKey {
    pub const ALL: [Self; 17] = [
        Self::Scope,
        Self::Mode,
        Self::Lockfile,
        Self::Gitignore,
        Self::Audit,
        Self::AuditEnabled,
        Self::AuditExclude,
        Self::FullDepth,
        Self::IncludeInternal,
        Self::Exclude,
        Self::Duplicates,
        Self::Symlinks,
        Self::GitSubmodules,
        Self::AgentsInclude,
        Self::AgentsExclude,
        Self::AgentsDefault,
        Self::WellKnownMaxIndexSize,
    ];

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.name() == text)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Scope => "scope",
            Self::Mode => "mode",
            Self::Lockfile => "lockfile",
            Self::Gitignore => "gitignore",
            Self::Audit => "audit",
            Self::AuditEnabled => "audit.enabled",
            Self::AuditExclude => "audit.exclude",
            Self::FullDepth => "full_depth",
            Self::IncludeInternal => "include_internal",
            Self::Exclude => "exclude",
            Self::Duplicates => "duplicates",
            Self::Symlinks => "symlinks",
            Self::GitSubmodules => "git.submodules",
            Self::AgentsInclude => "agents.include",
            Self::AgentsExclude => "agents.exclude",
            Self::AgentsDefault => "agents.default",
            Self::WellKnownMaxIndexSize => "well_known.max_index_size",
        }
    }

    /// The keys `config list` shows: every one except bare `audit`, which its
    /// two parts already cover.
    pub fn displayed() -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(|key| *key != Self::Audit)
    }

    pub fn names() -> Vec<&'static str> {
        Self::ALL.iter().map(|key| key.name()).collect()
    }

    /// Scope, audit and git decide what a trusted machine does, so a
    /// repository's own file may not change them.
    pub fn is_global_only(self) -> bool {
        matches!(
            self,
            Self::Scope | Self::Audit | Self::AuditEnabled | Self::AuditExclude | Self::GitSubmodules
        )
    }

    pub fn expected(self) -> String {
        match self {
            Self::Scope => InstallScope::expected(),
            Self::Mode => InstallMode::expected(),
            Self::Lockfile | Self::AuditEnabled | Self::FullDepth | Self::IncludeInternal => {
                "a boolean (true or false)".to_string()
            }
            Self::Gitignore => GitignoreMode::EXPECTED.to_string(),
            Self::Audit => "a boolean or a table with enabled and exclude".to_string(),
            Self::AuditExclude | Self::Exclude => "an array of non-empty strings".to_string(),
            Self::Duplicates => DuplicatePolicy::expected(),
            Self::Symlinks => SymlinkPolicy::expected(),
            Self::GitSubmodules => SubmodulePolicy::expected(),
            Self::AgentsInclude | Self::AgentsExclude | Self::AgentsDefault => {
                "an array of valid agent ids".to_string()
            }
            Self::WellKnownMaxIndexSize => MaxIndexSize::EXPECTED.to_string(),
        }
    }
}

impl fmt::Display for ConfigKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
