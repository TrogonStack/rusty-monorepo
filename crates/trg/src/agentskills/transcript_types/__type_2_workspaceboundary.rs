#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The directory a run is allowed to touch.
///
/// trg invokes third-party runner CLIs as they ship, so it cannot confine their
/// reads. The boundary exists to report what a run touched outside its
/// workspace, never to prevent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBoundary {
    pub(super) roots: Vec<PathBuf>,
}

impl WorkspaceBoundary {
    pub fn at(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        let mut roots = vec![root.to_path_buf()];
        match std::fs::canonicalize(root) {
            Ok(canonical) if canonical != root => roots.push(canonical),
            _ => {}
        }
        Self { roots }
    }

    /// No boundary is known, so nothing can be reported as outside it.
    pub fn unknown() -> Self {
        Self { roots: Vec::new() }
    }

    pub fn contains(&self, candidate: &str) -> bool {
        if self.roots.is_empty() {
            return true;
        }
        let Some(candidate) = host_path(candidate, home_dir()) else {
            return false;
        };
        self.roots
            .iter()
            .any(|root| lexical_resolve(root, &candidate).starts_with(root))
    }
}
