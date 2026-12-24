#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The lower bound `--min-agreement` gates on.
///
/// Distinct from `HeadroomThreshold` despite the identical `(0, 1]` shape: a headroom
/// threshold names a ceiling a with_skill arm has run out of room below, and this names a
/// floor an LLM grader's trustworthiness is not allowed to fall under. Folding the two
/// together would make one of the two read the other's doc comment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(transparent)]
pub struct AgreementThreshold(pub(super) f64);

impl AgreementThreshold {
    pub fn parse(value: f64) -> std::result::Result<Self, String> {
        if !value.is_finite() || value <= 0.0 || value > 1.0 {
            return Err(format!("a minimum agreement of {value} is not a proportion in (0, 1]"));
        }
        Ok(Self(value))
    }

    pub fn value(self) -> f64 {
        self.0
    }
}

impl<'de> Deserialize<'de> for AgreementThreshold {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = f64::deserialize(deserializer)?;
        Self::parse(raw).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for AgreementThreshold {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "AgreementThreshold".into()
    }

    /// Written by hand rather than derived, and kept as strict as `Deserialize`, for the
    /// same reason `HeadroomThreshold` is: a schema looser than its own parser would call
    /// a document conformant that its own builder would have refused to produce.
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "The LLM-grader agreement interval's lower bound must be at least this proportion. Greater than 0 and at most 1.",
            "type": "number",
            "exclusiveMinimum": 0.0,
            "maximum": 1.0
        })
    }
}

impl fmt::Display for AgreementThreshold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for AgreementThreshold {
    type Err = String;

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "The established command-line parser contract returns a field-specific String validation message instead of a source-bearing error"
        )
    )]
    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        let parsed: f64 = value
            .trim()
            .parse()
            .map_err(|_| format!("'{value}' is not a minimum agreement"))?;
        Self::parse(parsed)
    }
}
