#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How many whole-token occurrences an `identifier` grader accepts, with the
/// same rules `tool_used` holds its call counts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OccurrenceBounds(pub(super) CallBounds);

impl OccurrenceBounds {
    pub fn parse(min: usize, max: Option<usize>) -> std::result::Result<Self, String> {
        match max {
            Some(max) if max < min => Err(format!(
                "max {max} is below min {min}, so no number of occurrences satisfies it"
            )),
            None if min == 0 => {
                Err("min 0 without max accepts every run; give max to say the identifier must not appear".to_string())
            }
            _ => CallBounds::parse(min, max).map(Self),
        }
    }

    pub fn admits(&self, occurrences: usize) -> bool {
        self.0.admits(occurrences)
    }

    pub fn is_at_least_once(&self) -> bool {
        self.0 == CallBounds::at_least_once()
    }
}

impl fmt::Display for OccurrenceBounds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Serialize for OccurrenceBounds {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        DeclaredOccurrenceBounds {
            min: self.0.min(),
            max: self.0.max(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for OccurrenceBounds {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let declared = DeclaredOccurrenceBounds::deserialize(deserializer)?;
        Self::parse(declared.min, declared.max).map_err(de::Error::custom)
    }
}

impl JsonSchema for OccurrenceBounds {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        DeclaredOccurrenceBounds::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        DeclaredOccurrenceBounds::json_schema(generator)
    }
}
