#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A transcript a case would resume before its own prompt is sent.
///
/// No installed harness can adopt an arbitrary, case-authored transcript as history it
/// did not itself produce (see `HarnessControl::ConversationSeeding`), so this exists to
/// let a case say what it is asking for honestly rather than not at all: a run whose case
/// sets this is skipped, naming the reason, instead of silently starting a fresh
/// conversation and answering a different question than the one the case asked.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ConversationHistory(pub(super) RelativeSkillPath);

impl ConversationHistory {
    pub fn transcript(&self) -> &RelativeSkillPath {
        &self.0
    }
}
