use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use aws_lc_rs::rand;

/// Writes `content` next to `path` and renames it into place, writing through a symlinked
/// `path` so a dotfiles-managed link keeps pointing where it did.
pub fn write_file_atomic(path: &Path, content: &str) -> io::Result<()> {
    match OpenOptions::new().write(true).open(path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let temp = temp_path(&target)?;
    let written = fs::File::create(&temp)
        .and_then(|mut file| file.write_all(content.as_bytes()))
        .and_then(|()| fs::rename(&temp, &target));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

pub(super) fn random_hex(byte_count: usize) -> io::Result<String> {
    let mut bytes = vec![0u8; byte_count];
    rand::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(crate::agentskills::hex_encode(bytes))
}

fn temp_path(target: &Path) -> io::Result<PathBuf> {
    let mut name = target.as_os_str().to_os_string();
    name.push(format!(".{}.{}.tmp", std::process::id(), random_hex(6)?));
    Ok(PathBuf::from(name))
}

#[cfg(test)]
#[path = "atomic_write_tests.rs"]
mod tests;
