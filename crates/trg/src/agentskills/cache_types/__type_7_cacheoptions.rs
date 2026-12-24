#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, Default)]
pub struct CacheOptions {
    pub enabled: bool,
    pub reuse_completed: bool,
}
