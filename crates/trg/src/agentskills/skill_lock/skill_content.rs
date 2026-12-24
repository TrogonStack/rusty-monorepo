mod constants;
use constants::{EXCLUDED_DIRS, EXCLUDED_FILES};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::clone_roots::CloneRoots;
use super::content_hash::ContentHash;
use super::hashed_file::HashedFile;

pub fn is_excluded(name: &str, is_directory: bool) -> bool {
    EXCLUDED_FILES.contains(&name) || (is_directory && EXCLUDED_DIRS.contains(&name))
}

pub fn is_excluded_path(relative_path: &str) -> bool {
    let parts: Vec<&str> = relative_path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    parts
        .iter()
        .enumerate()
        .any(|(index, part)| is_excluded(part, index + 1 < parts.len()))
}

/// SHA-256 over files sorted by the bytes of their path, each framed as `path NUL length NUL content`.
/// Text files (those without a NUL byte) have CRLF folded to LF before they are measured and hashed.
pub fn hash_skill_files(files: &[HashedFile]) -> ContentHash {
    let mut entries: Vec<(Vec<u8>, Vec<u8>)> = files
        .iter()
        .map(|file| {
            (
                file.path.replace('\\', "/").into_bytes(),
                normalize_line_endings(&file.content),
            )
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    for (path, content) in &entries {
        hasher.update(path);
        hasher.update([0]);
        hasher.update(content.len().to_string().as_bytes());
        hasher.update([0]);
        hasher.update(content);
    }
    ContentHash::from_digest(hasher.finalize())
}

fn normalize_line_endings(content: &[u8]) -> Vec<u8> {
    if content.contains(&0) {
        return content.to_vec();
    }
    let mut out = Vec::with_capacity(content.len());
    let mut index = 0;
    while index < content.len() {
        if content[index] == b'\r' && content.get(index + 1) == Some(&b'\n') {
            out.push(b'\n');
            index += 2;
        } else {
            out.push(content[index]);
            index += 1;
        }
    }
    out
}

pub fn compute_skill_folder_hash(skill_dir: &Path, clones: &CloneRoots) -> io::Result<ContentHash> {
    Ok(hash_skill_files(&collect_skill_folder_files(skill_dir, clones)?))
}

pub fn compute_skill_file_hash(skill_dir: &Path, file_name: &str) -> io::Result<ContentHash> {
    let content = fs::read(skill_dir.join(file_name))?;
    Ok(hash_skill_files(&[HashedFile {
        path: file_name.to_string(),
        content,
    }]))
}

pub fn collect_skill_folder_files(skill_dir: &Path, clones: &CloneRoots) -> io::Result<Vec<HashedFile>> {
    let clone_root = clones.find(skill_dir)?;
    let real_skill_dir = fs::canonicalize(skill_dir)?;
    let root = clone_root.unwrap_or_else(|| real_skill_dir.clone());
    let mut files = Vec::new();
    collect_files(skill_dir, &real_skill_dir, "", &root, &BTreeSet::new(), &mut files)?;
    Ok(files)
}

fn collect_files(
    dir: &Path,
    real_dir: &Path,
    prefix: &str,
    root: &Path,
    ancestors: &BTreeSet<PathBuf>,
    results: &mut Vec<HashedFile>,
) -> io::Result<()> {
    if ancestors.contains(real_dir) {
        return Ok(());
    }
    let mut branch = ancestors.clone();
    branch.insert(real_dir.to_path_buf());

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let file_type = entry.file_type()?;
        if is_excluded(&name, file_type.is_dir()) {
            continue;
        }
        let full_path = entry.path();
        let relative_path = format!("{prefix}{name}");
        let mut is_directory = file_type.is_dir();
        let mut child_real: Option<PathBuf> = None;

        if file_type.is_symlink() {
            let Ok(target) = fs::canonicalize(&full_path) else {
                continue;
            };
            if !is_allowed_link_target(root, &target) {
                continue;
            }
            is_directory = fs::metadata(&target)?.is_dir();
            if is_directory && is_excluded(&name, true) {
                continue;
            }
            child_real = Some(target);
        } else if !is_directory && !file_type.is_file() {
            continue;
        }

        if is_directory {
            let real = child_real.unwrap_or_else(|| real_dir.join(&name));
            collect_files(&full_path, &real, &format!("{relative_path}/"), root, &branch, results)?;
        } else {
            results.push(HashedFile {
                path: relative_path,
                content: fs::read(&full_path)?,
            });
        }
    }
    Ok(())
}

/// True if the canonical `target` stays inside `root` and outside any `.git` directory.
pub fn is_allowed_link_target(root: &Path, target: &Path) -> bool {
    match target.strip_prefix(root) {
        Ok(relative) => !relative
            .components()
            .any(|part| part.as_os_str().to_string_lossy().to_lowercase() == ".git"),
        Err(_) => false,
    }
}

#[cfg(test)]
#[path = "skill_content_tests.rs"]
mod tests;
