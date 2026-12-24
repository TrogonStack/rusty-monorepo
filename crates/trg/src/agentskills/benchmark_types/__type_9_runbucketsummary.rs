#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RunBucketSummary {
    pub run_count: usize,
    pub duration_ms: DurationStats,
    pub tokens: TokenStats,
    pub missing_timing: usize,
}
