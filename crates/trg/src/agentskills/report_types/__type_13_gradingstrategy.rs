#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One grading strategy that was used to produce the results in this report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GradingStrategy {
    #[serde(flatten)]
    pub grader: GraderChoice,
    /// Whether the pass that used this strategy rejected an ungradeable assertion
    /// instead of recording it as ungraded.
    pub strict: bool,
}
