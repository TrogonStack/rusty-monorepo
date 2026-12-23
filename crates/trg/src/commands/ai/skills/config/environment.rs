use crate::agentskills::settings::config_file::ConfigFile;
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::agentskills::settings::location::GlobalConfigLocation;
use crate::agentskills::settings::project_root::ProjectRoot;

/// Where the two config files are for this invocation.
pub struct Environment<'a> {
    pub global: &'a GlobalConfigLocation,
    pub root: ProjectRoot,
}

impl<'a> Environment<'a> {
    pub fn detect(global: &'a GlobalConfigLocation) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        Self {
            global,
            root: ProjectRoot::discover(&cwd, global.path()),
        }
    }

    pub fn file(&self, scope: ConfigScope) -> ConfigFile {
        ConfigFile::scoped(scope, &self.root, self.global)
    }
}
