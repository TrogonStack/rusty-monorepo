#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How much one grader's result counts toward its case's score, relative to
/// every other grader and free-text assertion in the same case.
///
/// Always positive. A grader worth nothing to the score belongs out of the
/// case entirely, scored with `arm: with_only` rather than weighted to zero,
/// and a negative weight has no share of a score to subtract from, so
/// neither reading is one this type can hold.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
#[schemars(schema_with = "grader_weight_schema")]
pub struct GraderWeight(pub(super) f64);

impl GraderWeight {
    pub const fn unweighted() -> Self {
        Self(1.0)
    }

    pub fn parse(weight: f64) -> std::result::Result<Self, String> {
        if !weight.is_finite() {
            return Err("grader weight must be a finite number".to_string());
        }
        if weight <= 0.0 {
            return Err(
                "grader weight must be greater than zero: a grader worth nothing to the score belongs out of the case (declare 'arm': 'with_only' instead of weighting it to zero), and a negative weight has no share of a score to subtract from"
                    .to_string(),
            );
        }
        Ok(Self(weight))
    }

    pub fn value(self) -> f64 {
        self.0
    }
}

impl Default for GraderWeight {
    fn default() -> Self {
        Self::unweighted()
    }
}

impl<'de> Deserialize<'de> for GraderWeight {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = f64::deserialize(deserializer)?;
        Self::parse(value).map_err(de::Error::custom)
    }
}
