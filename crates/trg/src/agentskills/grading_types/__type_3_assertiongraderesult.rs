#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct AssertionGradeResult {
    #[schemars(length(min = 1))]
    pub assertion: String,
    pub passed: bool,
    pub evidence: String,
    pub grader: GraderInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    /// Present when the property cannot be observed on the runner that produced
    /// the run. Such a result is neither a pass nor a failure, so it is excluded
    /// from `summary.pass_rate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsupported: Option<String>,
    /// Present when the grader presupposes the skill, so its `passed` value is
    /// an indicator to read rather than a score to count. Kept out of
    /// `summary.pass_rate` in both arms, so the gap between them measures the
    /// work and not the premise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excluded: Option<String>,
    /// No grader could answer this assertion at all: it deferred to a judge and
    /// grading ran under `--grader none`, so no judge was consulted. Distinct from
    /// `unsupported`, which means a grader existed and the harness could not answer
    /// it, and from `excluded`, which means the author scoped it to the other arm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ungraded: Option<String>,
    /// How a panel of judges split, present only when more than one opinion was taken.
    /// A single opinion has no split to report, and `passed` already carries it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub votes: Option<JudgeVoteTally>,
    /// How much this result counts toward its case's score, relative to the
    /// rest of the case. Absent whenever the declaring grader left it
    /// unweighted, so an undeclared weight cannot be told apart in the
    /// serialized form from a build that predates weighting at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<GraderWeight>,
}

impl AssertionGradeResult {
    pub fn is_unsupported(&self) -> bool {
        self.unsupported.is_some()
    }

    pub fn is_excluded(&self) -> bool {
        self.excluded.is_some()
    }

    pub fn is_ungraded(&self) -> bool {
        self.ungraded.is_some()
    }

    pub fn outcome(&self) -> AssertionOutcome {
        if self.is_excluded() {
            AssertionOutcome::Excluded
        } else if self.is_unsupported() {
            AssertionOutcome::Unsupported
        } else if self.is_ungraded() {
            AssertionOutcome::Ungraded
        } else {
            AssertionOutcome::Scored
        }
    }

    pub fn is_scored(&self) -> bool {
        self.outcome() == AssertionOutcome::Scored
    }

    pub fn effective_weight(&self) -> GraderWeight {
        self.weight.unwrap_or_default()
    }
}
