#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioPair {
    pub a: ScenarioKind,
    pub b: ScenarioKind,
}

impl ScenarioPair {
    pub fn parse(raw: &str) -> Result<Self, EvalError> {
        let (left, right) = raw.split_once(':').ok_or_else(|| {
            EvalError::Validation(
                super::super::validation::ValidationError::for_field(
                    "pair",
                    format!("expected '<scenario>:<scenario>', got '{raw}'"),
                )
                .into(),
            )
        })?;

        let a = parse_scenario_kind(left.trim(), "pair")?;
        let b = parse_scenario_kind(right.trim(), "pair")?;
        if a == b {
            return Err(EvalError::Validation(
                super::super::validation::ValidationError::for_field(
                    "pair",
                    format!("scenarios must differ, got '{raw}'"),
                )
                .into(),
            ));
        }

        Ok(Self { a, b })
    }
}
