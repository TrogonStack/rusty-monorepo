#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A tool a `tool_order` pair names: either just its name, or its name
/// together with a pattern the call's arguments must match.
///
/// Folding the qualified shape into an object rather than adding a second
/// `input_match` field to `ToolOrderCheck` is what lets `before` and `after`
/// each carry their own pattern independently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ToolReference {
    Named(ToolName),
    WithInputMatch { tool: ToolName, input_match: RegexPattern },
}

impl ToolReference {
    pub(super) fn tool(&self) -> &ToolName {
        match self {
            Self::Named(tool) => tool,
            Self::WithInputMatch { tool, .. } => tool,
        }
    }

    pub(super) fn input_match(&self) -> Option<&RegexPattern> {
        match self {
            Self::Named(_) => None,
            Self::WithInputMatch { input_match, .. } => Some(input_match),
        }
    }
}

impl fmt::Display for ToolReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.input_match() {
            Some(pattern) => write!(f, "'{}'{}", self.tool(), naming(pattern)),
            None => write!(f, "'{}'", self.tool()),
        }
    }
}
