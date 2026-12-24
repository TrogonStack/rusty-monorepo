use std::io;
use std::path::{Component, Path, PathBuf};

/// True when `target` is `base` or lies beneath it, judged on the paths alone with no symlink resolution.
pub fn is_path_safe(base: &Path, target: &Path) -> io::Result<bool> {
    let base = lexical_absolute(base)?;
    let target = lexical_absolute(target)?;
    Ok(target.starts_with(&base))
}

pub(super) fn lexical_absolute(path: &Path) -> io::Result<PathBuf> {
    Ok(lexical_normalize(&std::path::absolute(path)?))
}

pub(super) fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut rooted = false;
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() && !rooted {
                    out.push("..");
                }
            }
            Component::RootDir => {
                rooted = true;
                out.push(component.as_os_str());
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
#[path = "path_safety_tests.rs"]
mod tests;
