#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScenarioBenchmark {
    pub completed: CompletedBucket,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<RunBucketSummary>,
    pub skipped: SkippedBucket,
}
