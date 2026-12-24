#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MockType {
    Fixed,
}

impl MockType {
    pub(super) fn parse(raw: &str, path: &Path) -> Result<Self, MocksError> {
        match raw {
            "fixed" => Ok(Self::Fixed),
            other => Err(MocksError::UnsupportedMockType {
                path: path.to_path_buf(),
                found: other.to_string(),
            }),
        }
    }
}
