#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether an `llm` grader's `target` came from the author or from the field's
/// default.
///
/// A bare `GradeTarget` cannot answer that question: `#[serde(default)]` fills
/// the field in either case, so by the time the grader is deserialized, an
/// omitted `target` and one written out as `final_text` look identical. That
/// distinction decides whether re-serializing the grader writes `target` back
/// out or leaves it omitted the way the author wrote it, so it has to survive
/// deserialization as part of the value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TargetDeclaration {
    #[default]
    Default,
    Named(GradeTarget),
}

impl TargetDeclaration {
    pub fn resolve(&self) -> GradeTarget {
        match self {
            Self::Default => GradeTarget::default(),
            Self::Named(target) => target.clone(),
        }
    }

    pub fn is_explicit(&self) -> bool {
        matches!(self, Self::Named(_))
    }
}

impl<'de> Deserialize<'de> for TargetDeclaration {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        GradeTarget::deserialize(deserializer).map(Self::Named)
    }
}

impl Serialize for TargetDeclaration {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.resolve().serialize(serializer)
    }
}
