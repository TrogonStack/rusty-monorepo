#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Regex flags, mapped one-to-one onto what the `regex` crate's builder
/// offers: `i` for case-insensitive, `m` for multi-line (`^`/`$` match at
/// line boundaries), and `s` for dot-matches-newline. Anything else is
/// rejected rather than silently ignored.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, JsonSchema)]
#[schemars(schema_with = "regex_flags_schema")]
pub struct RegexFlags(pub(super) String);

impl RegexFlags {
    pub fn parse(value: impl Into<String>) -> std::result::Result<Self, String> {
        let value = value.into();
        if let Some(c) = value.chars().find(|c| !matches!(c, 'i' | 'm' | 's')) {
            return Err(format!("unsupported regex flag '{c}': only i, m, and s are supported"));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn apply(&self, builder: &mut regex::RegexBuilder) {
        for flag in self.0.chars() {
            match flag {
                'i' => {
                    builder.case_insensitive(true);
                }
                'm' => {
                    builder.multi_line(true);
                }
                's' => {
                    builder.dot_matches_new_line(true);
                }
                other => unreachable!("flag '{other}' should have been rejected at construction"),
            }
        }
    }
}

impl fmt::Display for RegexFlags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RegexFlags {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(de::Error::custom)
    }
}
