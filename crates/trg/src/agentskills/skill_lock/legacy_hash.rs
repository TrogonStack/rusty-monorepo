mod constants;
use constants::ASCII_PUNCTUATION_ORDER;
use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::content_hash::ContentHash;

/// The version 1 content hash: unframed path and raw content, files ordered by `localeCompare`.
///
/// Only used to confirm a version 1 lock still describes what is installed. Node orders paths
/// with the host's ICU locale, which is not reproducible here, so [`collate`] approximates the
/// root collation. When the approximation disagrees with the one that wrote the lock, the hash
/// differs and the entry migrates with no hash, which reports as modified instead of tracked.
pub fn compute_legacy_skill_folder_hash(skill_dir: &Path) -> io::Result<ContentHash> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    collect(skill_dir, skill_dir, &mut files)?;
    files.sort_by(|a, b| collate(&a.0, &b.0));

    let mut hasher = Sha256::new();
    for (path, content) in &files {
        hasher.update(path.as_bytes());
        hasher.update(content);
    }
    Ok(ContentHash::from_digest(hasher.finalize()))
}

fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, Vec<u8>)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if file_type.is_dir() {
            if name == ".git" || name == "node_modules" {
                continue;
            }
            collect(root, &entry.path(), files)?;
        } else if file_type.is_file() {
            let path = entry.path();
            let relative = path.strip_prefix(root).map_err(io::Error::other)?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            files.push((relative, fs::read(&path)?));
        }
    }
    Ok(())
}

fn primary_weight(c: char) -> (u8, u32) {
    if let Some(position) = ASCII_PUNCTUATION_ORDER.find(c) {
        (0, position as u32)
    } else if c.is_ascii_digit() {
        (1, c as u32)
    } else if c.is_alphabetic() {
        (2, c.to_lowercase().next().map_or(c as u32, |lower| lower as u32))
    } else {
        (3, c as u32)
    }
}

/// Root collation approximation: punctuation, then digits, then letters ignoring case,
/// with lowercase ahead of uppercase only to break an otherwise equal comparison.
pub(super) fn collate(a: &str, b: &str) -> Ordering {
    let primary = |s: &str| s.chars().map(primary_weight).collect::<Vec<_>>();
    let tertiary = |s: &str| s.chars().map(|c| u8::from(c.is_uppercase())).collect::<Vec<_>>();
    primary(a).cmp(&primary(b)).then_with(|| tertiary(a).cmp(&tertiary(b)))
}

#[cfg(test)]
#[path = "legacy_hash_tests.rs"]
mod tests;
