#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactedCommandLine(pub String);

impl RedactedCommandLine {
    pub fn into_inner(self) -> String {
        self.0
    }
}
