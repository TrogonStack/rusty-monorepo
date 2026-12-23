use std::path::{Component, Path, PathBuf};

use super::path_safety::lexical_normalize;

/// A local source as `trg.lock` stores it: relative to `root`, with `/` separators, so the
/// file means the same thing on every checkout. Paths outside `root` keep their leading `..`.
pub fn portable_local_source(source: &str, root: &Path) -> String {
    let root = lexical_normalize(root);
    let absolute = lexical_normalize(&root.join(source));
    let relative = relative_path(&root, &absolute);
    let portable = relative.to_string_lossy().replace('\\', "/");
    if portable.is_empty() {
        ".".to_string()
    } else if portable == ".." || portable.starts_with("../") {
        portable
    } else {
        format!("./{portable}")
    }
}

pub fn resolve_local_source(source: &str, root: &Path) -> PathBuf {
    lexical_normalize(&root.join(source))
}

fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in shared..from.len() {
        out.push("..");
    }
    for component in &to[shared..] {
        out.push(component.as_os_str());
    }
    out
}

#[cfg(test)]
#[path = "local_source_tests.rs"]
mod tests;
