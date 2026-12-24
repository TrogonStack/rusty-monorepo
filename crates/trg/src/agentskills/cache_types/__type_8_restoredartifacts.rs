#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How much a cache hit copied into the run reusing it, so the cost of a hit is visible
/// next to the cost of executing the run it replaced.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RestoredArtifacts {
    pub(super) files: u64,
    pub(super) bytes: u64,
}

impl RestoredArtifacts {
    pub fn files(&self) -> u64 {
        self.files
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub(super) fn add_file(&mut self, bytes: u64) {
        self.files += 1;
        self.bytes += bytes;
    }
}
