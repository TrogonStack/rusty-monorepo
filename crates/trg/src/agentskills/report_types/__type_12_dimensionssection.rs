#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DimensionsSection {
    pub eval_cases: Vec<EvalCaseDimension>,
    pub assertions: Vec<AssertionDimension>,
    pub skill_revisions: Vec<SkillRevisionDimension>,
    pub model_configs: Vec<ModelConfigDimension>,
    pub scenarios: Vec<ScenarioDimension>,
    /// The distinct grading strategies actually applied to this report.
    ///
    /// `eval grade` can run more than once over the same bundle, a rerun under a
    /// different judge included, and each distinct strategy is recorded once here. This
    /// is not the graders an eval case declares in its suite; those show up in
    /// `assertions` by way of each case's `assertion_ids`.
    pub grading_strategies: Vec<GradingStrategy>,
}
