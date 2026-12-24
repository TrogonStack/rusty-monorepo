#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone)]
pub struct CompiledSuite {
    pub suite: EvalSuite,
    pub source: EvalSource,
    pub hash: String,
}
