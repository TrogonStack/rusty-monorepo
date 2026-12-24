#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug)]
pub struct PreparedRun {
    pub prompt: String,
    pub environment: RunEnvironment,
}
