#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An exact number of regex matches a `regex` grader must find.
///
/// Zero is refused: `negate` without a `count` already asks for the pattern
/// to be absent, so `count: 0` would only be a second spelling of that same
/// check, in either polarity of `negate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(schema_with = "match_count_schema")]
pub struct MatchCount(pub(super) usize);

impl MatchCount {
    pub fn parse(value: usize) -> std::result::Result<Self, String> {
        if value == 0 {
            return Err(
                "count 0 duplicates what negate without a count already means; drop count and use negate to ask for zero matches"
                    .to_string(),
            );
        }
        Ok(Self(value))
    }

    pub fn get(&self) -> usize {
        self.0
    }
}

impl fmt::Display for MatchCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl<'de> Deserialize<'de> for MatchCount {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = usize::deserialize(deserializer)?;
        Self::parse(value).map_err(de::Error::custom)
    }
}
