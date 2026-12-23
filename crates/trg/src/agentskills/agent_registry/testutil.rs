use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use super::machine::Machine;
use super::platform::Platform;
use crate::fs::FileSystem;

#[derive(Default)]
pub struct FakeFs {
    dirs: RefCell<BTreeSet<PathBuf>>,
    files: RefCell<BTreeMap<PathBuf, String>>,
}

impl FakeFs {
    pub fn with_dirs(paths: &[&str]) -> Self {
        let fs = Self::default();
        for path in paths {
            fs.dirs.borrow_mut().insert(PathBuf::from(path));
        }
        fs
    }

    pub fn add_file(&self, path: &str, contents: &str) {
        self.files
            .borrow_mut()
            .insert(PathBuf::from(path), contents.to_string());
    }
}

impl FileSystem for FakeFs {
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        self.files
            .borrow()
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing"))
    }

    fn read_bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.read_to_string(path).map(String::into_bytes)
    }

    fn write(&self, path: &Path, contents: &str) -> io::Result<()> {
        self.files.borrow_mut().insert(path.to_path_buf(), contents.to_string());
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        self.dirs.borrow().contains(path) || self.files.borrow().contains_key(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.borrow().contains_key(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.dirs.borrow().contains(path)
    }

    fn is_symlink(&self, _path: &Path) -> bool {
        false
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        let children = self
            .dirs
            .borrow()
            .iter()
            .chain(self.files.borrow().keys())
            .filter(|candidate| candidate.parent() == Some(path))
            .cloned()
            .collect();
        Ok(children)
    }
}

pub fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: BTreeMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |key| map.get(key).cloned()
}

pub use super::constants::{CWD, HOME};

pub fn machine<'a>(env: &'a impl Fn(&str) -> Option<String>, fs: &'a FakeFs, platform: Platform) -> Machine<'a> {
    Machine::new(env, fs, PathBuf::from(HOME), PathBuf::from(CWD), platform)
}
