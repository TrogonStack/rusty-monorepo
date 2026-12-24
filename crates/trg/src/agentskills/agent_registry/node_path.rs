//! Path arithmetic with the semantics of Node's `path.join`, `path.resolve` and the
//! home-prefix expansion upstream applies, so resolved directories match byte for byte.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

pub fn normalize(path: &Path) -> PathBuf {
    let rooted = path.has_root();
    let mut parts: Vec<OsString> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                if parts.last().is_some_and(|last| last != "..") {
                    parts.pop();
                } else if !rooted {
                    parts.push(OsString::from(".."));
                }
            }
            Component::Normal(part) => parts.push(part.to_os_string()),
        }
    }
    let mut out = if rooted { PathBuf::from("/") } else { PathBuf::new() };
    out.extend(parts);
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

pub fn join(base: &Path, relative: &str) -> PathBuf {
    let mut joined = base.as_os_str().to_os_string();
    joined.push("/");
    joined.push(relative);
    normalize(Path::new(&joined))
}

pub fn resolve(working_dir: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize(path)
    } else {
        normalize(&working_dir.join(path))
    }
}

pub fn expand_home_prefix(value: &str, home: &Path) -> PathBuf {
    if value == "~" {
        return home.to_path_buf();
    }
    match value.strip_prefix("~/").or_else(|| value.strip_prefix("~\\")) {
        Some(rest) => rest
            .split(['/', '\\'])
            .filter(|segment| !segment.is_empty())
            .fold(home.to_path_buf(), |acc, segment| join(&acc, segment)),
        None => PathBuf::from(value),
    }
}

#[cfg(test)]
#[path = "node_path_tests.rs"]
mod tests;
