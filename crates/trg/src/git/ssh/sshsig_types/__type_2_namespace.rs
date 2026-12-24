#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a signature is for, such as `git`. A verifier names the namespace it
/// expects, so this is what stops a signature from being accepted elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Namespace(pub(super) String);

impl Namespace {
    pub fn new(name: impl Into<String>) -> Result<Self, EmptyNamespaceError> {
        let name = name.into();
        if name.is_empty() {
            return Err(EmptyNamespaceError);
        }
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
