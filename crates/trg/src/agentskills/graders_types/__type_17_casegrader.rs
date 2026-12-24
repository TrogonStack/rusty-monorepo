#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A grader as a case declares it, together with the arm scope that decides
/// whether its result counts toward the score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CaseGrader {
    #[serde(flatten)]
    pub grader: Grader,
    #[serde(default, skip_serializing_if = "is_default_arm")]
    pub arm: GraderArm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<GraderName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<GraderWeight>,
}

impl CaseGrader {
    pub fn new(grader: Grader) -> Self {
        Self {
            grader,
            arm: GraderArm::default(),
            name: None,
            weight: None,
        }
    }

    pub fn counts_toward_score(&self) -> bool {
        self.exclusion_reason().is_none()
    }

    /// The weight to score this grader's result at, `unweighted` when the
    /// case did not declare one, so undeclared weight always resolves to the
    /// value that reproduces today's plain average.
    pub fn effective_weight(&self) -> GraderWeight {
        self.weight.unwrap_or_default()
    }

    /// Why this grader is reported but not scored, when that is the case.
    pub fn exclusion_reason(&self) -> Option<String> {
        match self.arm {
            GraderArm::Both => None,
            GraderArm::WithOnly => Some(format!(
                "declared 'arm': '{}', so it is reported in both arms and scored in neither",
                GraderArm::WithOnly.as_str()
            )),
            GraderArm::Auto if self.grader.presupposes_the_skill() => Some(format!(
                "'{}' is settled by whether the skill was staged rather than by the run, so it is reported in both arms and scored in neither; declare 'arm': '{}' to score it anyway",
                self.grader.kind(),
                GraderArm::Both.as_str()
            )),
            GraderArm::Auto => None,
        }
    }
}

impl From<Grader> for CaseGrader {
    fn from(grader: Grader) -> Self {
        Self::new(grader)
    }
}
