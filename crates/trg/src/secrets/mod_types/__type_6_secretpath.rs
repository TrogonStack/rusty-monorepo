#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A validated path addressing one map of secrets.
///
/// Structural validation only. A path is not a secret, so it prints in full.
/// Character-set restrictions belong at the backend boundary that needs them:
/// the Keychain takes an arbitrary opaque account string, so anything the user
/// can name a server is legal here.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SecretPath(pub(super) String);

impl SecretPath {
    pub fn parse(raw: &str) -> Result<Self, PathError> {
        if raw.is_empty() {
            return Err(PathError::Empty);
        }
        if raw.contains('#') {
            return Err(PathError::Hash(raw.to_string()));
        }
        if raw.starts_with('/') || raw.ends_with('/') {
            return Err(PathError::Slash(raw.to_string()));
        }
        for segment in raw.split('/') {
            if segment.is_empty() {
                return Err(PathError::EmptySegment(raw.to_string()));
            }
            if segment == "." || segment == ".." {
                return Err(PathError::DotSegment(raw.to_string()));
            }
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Join a backend-owned prefix onto this path.
    ///
    /// The prefix lives on the backend, not on the path, because the same
    /// logical reference can address two backends with different prefixes.
    pub fn with_prefix(&self, prefix: &str) -> String {
        if prefix.is_empty() {
            self.0.clone()
        } else {
            format!("{prefix}/{}", self.0)
        }
    }
}

impl fmt::Display for SecretPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for SecretPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretPath({:?})", self.0)
    }
}
