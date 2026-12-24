#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone)]
pub struct FailedAssertionDetail {
    pub run_id: Option<String>,
    pub workspace: String,
    pub file: String,
    pub line: u32,
    pub text: String,
}
