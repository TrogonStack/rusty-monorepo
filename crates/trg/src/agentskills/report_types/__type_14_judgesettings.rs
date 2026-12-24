#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The judge a grading pass resolved, when it resolved one.
///
/// Shared by `Llm`, where a judge is always resolved, and `Auto`, where whether one was
/// resolved depends on what the suite declares, so there is one definition of what
/// "which judge" means rather than a copy living inside each variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JudgeSettings {
    pub provider: JudgeProvider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub votes: JudgeVotes,
}
