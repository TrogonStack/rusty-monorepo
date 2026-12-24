#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every variant is a struct variant, even the ones with a single field, so that an
/// internally tagged encoding always has a map to attach `kind` to. A newtype variant
/// wrapping a bare string or array cannot be represented that way; serde only discovers
/// that at serialization time, so the invalid shape does not fail to compile, it panics
/// the first time a mock declaring `expect` reaches `content_hash`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExpectConstraint {
    Regex { pattern: RegexPattern },
    Literal { value: String },
    OneOf { values: Vec<String> },
    TypeName { type_name: JsonTypeName },
}

impl ExpectConstraint {
    pub(super) fn from_pod(pod: &Pod, path: &Path, expect_path: &str) -> Result<Self, MocksError> {
        match pod {
            Pod::String(raw) => Self::from_string_value(raw, path, expect_path),
            Pod::Array(items) => {
                let mut literals = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        Pod::String(s) => literals.push(s.clone()),
                        _ => {
                            return Err(MocksError::UnsupportedConstraintShape {
                                path: path.to_path_buf(),
                                expect_path: expect_path.to_string(),
                                source: None,
                            })
                        }
                    }
                }
                Ok(Self::OneOf { values: literals })
            }
            _ => Err(MocksError::UnsupportedConstraintShape {
                path: path.to_path_buf(),
                expect_path: expect_path.to_string(),
                source: None,
            }),
        }
    }

    /// A `/.../` constraint is compiled here, where the file that declares it is still in
    /// hand, rather than where it is matched. A pattern that fails to compile at match time
    /// is indistinguishable from one that simply did not match: the case reports a violation
    /// naming the call, and the typo in the mock never surfaces at all.
    pub(super) fn from_string_value(raw: &str, path: &Path, expect_path: &str) -> Result<Self, MocksError> {
        if raw.len() >= 2 && raw.starts_with('/') && raw.ends_with('/') {
            let pattern = &raw[1..raw.len() - 1];
            return match RegexPattern::parse(pattern) {
                Ok(pattern) => Ok(Self::Regex { pattern }),
                Err(source) => Err(MocksError::InvalidExpectRegex {
                    path: path.to_path_buf(),
                    expect_path: expect_path.to_string(),
                    pattern: pattern.to_string(),
                    source,
                }),
            };
        }
        if let Some(type_name) = JsonTypeName::parse(raw) {
            return Ok(Self::TypeName { type_name });
        }
        Ok(Self::Literal { value: raw.to_string() })
    }

    pub(super) fn describe(&self) -> String {
        match self {
            Self::Regex { pattern } => format!("/{pattern}/"),
            Self::Literal { value } => value.clone(),
            Self::OneOf { values } => values.join(", "),
            Self::TypeName { type_name } => type_name.label().to_string(),
        }
    }

    pub(super) fn matches(&self, value: &serde_json::Value) -> bool {
        match self {
            Self::Literal { value: expected } => value_as_text(value).is_some_and(|actual| actual == *expected),
            Self::OneOf { values: options } => value_as_text(value).is_some_and(|actual| options.contains(&actual)),
            Self::TypeName { type_name } => type_name.matches(value),
            Self::Regex { pattern } => {
                let compiled = pattern.compile();
                value_as_text(value).is_some_and(|actual| compiled.is_match(&actual))
            }
        }
    }
}
