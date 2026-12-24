#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, Default)]
pub struct EvalLintOptions {
    pub allow_empty_graders: bool,
    pub max_fixture_bytes: Option<u64>,
}
