use std::path::{Path, PathBuf};

use super::agent_env::AgentEnv;
use super::node_path::join;
use super::platform::Platform;
use crate::fs::FileSystem;

pub struct Machine<'a> {
    env: &'a dyn AgentEnv,
    fs: &'a dyn FileSystem,
    home: PathBuf,
    working_dir: PathBuf,
    platform: Platform,
}

impl<'a> Machine<'a> {
    pub fn new(
        env: &'a dyn AgentEnv,
        fs: &'a dyn FileSystem,
        home: PathBuf,
        working_dir: PathBuf,
        platform: Platform,
    ) -> Self {
        Self {
            env,
            fs,
            home,
            working_dir,
            platform,
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn working_dir(&self) -> &Path {
        &self.working_dir
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn env(&self) -> &dyn AgentEnv {
        self.env
    }

    pub fn fs(&self) -> &dyn FileSystem {
        self.fs
    }

    pub fn exists(&self, path: &Path) -> bool {
        self.fs.exists(path)
    }

    pub fn config_home(&self) -> PathBuf {
        match self.env.non_empty("XDG_CONFIG_HOME") {
            Some(value) => PathBuf::from(value),
            None => join(&self.home, ".config"),
        }
    }

    pub fn env_home(&self, var: &str, fallback: &str) -> PathBuf {
        match self.env.non_empty(var) {
            Some(value) => PathBuf::from(value),
            None => join(&self.home, fallback),
        }
    }
}
