#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which side of the train/test boundary a case belongs to.
///
/// A suite that never withholds a case from training cannot tell a skill that got
/// better from one that learned the suite, and every overfitting check depends on a
/// split existing. A case declares its side as a typed field rather than a tag
/// convention, so nothing downstream has to trust that a tag was spelled consistently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvalSplit {
    #[default]
    Train,
    Test,
}

impl EvalSplit {
    pub const ALL: [Self; 2] = [Self::Train, Self::Test];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::Test => "test",
        }
    }
}
