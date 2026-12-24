#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, Default)]
pub struct EvalCheckOptions {
    pub require_graders: bool,
    pub max_fixture_bytes: Option<u64>,
}
