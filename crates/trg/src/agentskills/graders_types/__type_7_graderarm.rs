#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which arm of a with-skill versus without-skill comparison a grader is
/// allowed to score in.
///
/// A check that presupposes the skill can only ever pass where the skill is
/// present, so scoring it would credit the skill for its own premise and widen
/// the reported gap between the arms by exactly the number of such checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GraderArm {
    /// Let the grader decide: one that presupposes the skill is reported but
    /// never scored, and everything else is scored.
    #[default]
    Auto,
    /// Report the result in both arms and score it in neither.
    WithOnly,
    /// Score in both arms even though the grader presupposes the skill, which
    /// is how a "the skill must not be engaged" expectation is written.
    Both,
}

impl GraderArm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::WithOnly => "with_only",
            Self::Both => "both",
        }
    }
}
