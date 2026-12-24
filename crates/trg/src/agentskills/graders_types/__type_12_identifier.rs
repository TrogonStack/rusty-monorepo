#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One token an `identifier` grader looks for as a whole name, so that
/// `rubric` is not found inside `rubrics` or `getRubric`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(schema_with = "identifier_schema")]
pub struct Identifier(pub(super) String);

impl Identifier {
    pub fn parse(value: impl Into<String>) -> std::result::Result<Self, String> {
        let value = value.into();
        if value.is_empty() {
            return Err("identifier must not be empty".to_string());
        }
        if value.chars().any(char::is_whitespace) {
            return Err(format!(
                "identifier '{value}' holds whitespace; an identifier is one token, so use contains for a phrase"
            ));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Byte offsets of every whole-token occurrence in `text`. A side of the
    /// identifier that ends in a name character only matches where the text does
    /// not carry on with one, which is the same rule as a regex `\b`.
    pub(super) fn occurrences_in(needle: &str, text: &str) -> Vec<usize> {
        let starts_with_name = needle.chars().next().is_some_and(is_name_char);
        let ends_with_name = needle.chars().next_back().is_some_and(is_name_char);
        text.match_indices(needle)
            .filter(|(start, found)| {
                let before = text[..*start].chars().next_back();
                let after = text[start + found.len()..].chars().next();
                !(starts_with_name && before.is_some_and(is_name_char))
                    && !(ends_with_name && after.is_some_and(is_name_char))
            })
            .map(|(start, _)| start)
            .collect()
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Identifier {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(de::Error::custom)
    }
}
