use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Directories this process cloned itself.
///
/// Symlinks inside a skill may point anywhere within the clone, so a folder hash inside one
/// uses the clone as its boundary. Kept in memory only, so a local source cannot claim
/// clone provenance by writing a marker to disk.
#[derive(Debug, Default, Clone)]
pub struct CloneRoots(BTreeSet<PathBuf>);

impl CloneRoots {
    pub fn mark(&mut self, dir: &Path) {
        if let Ok(real) = fs::canonicalize(dir) {
            self.0.insert(real);
        }
    }

    pub fn unmark(&mut self, dir: &Path) {
        let real = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        self.0.remove(&real);
    }

    pub fn find(&self, path: &Path) -> io::Result<Option<PathBuf>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let mut dir = fs::canonicalize(path)?;
        loop {
            if self.0.contains(&dir) {
                return Ok(Some(dir));
            }
            let git = fs::symlink_metadata(dir.join(".git"));
            if git.is_ok_and(|meta| meta.is_dir()) {
                return Ok(None);
            }
            match dir.parent() {
                Some(parent) => dir = parent.to_path_buf(),
                None => return Ok(None),
            }
        }
    }
}
