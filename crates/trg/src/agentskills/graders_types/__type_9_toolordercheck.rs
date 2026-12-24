#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a `tool_order` grader checks: either a whole ordered subsequence, or
/// that one tool ran before another.
///
/// The two shapes are pulled apart rather than folded into optional fields on
/// one struct, because "tools" and "before"/"after" answer different
/// questions, and a case that set both, or only one of the pair, would be
/// ambiguous about which question it meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolOrderCheck {
    Subsequence(Vec<ToolName>),
    Pair {
        before: ToolReference,
        after: ToolReference,
    },
}

impl ToolOrderCheck {
    pub(super) fn parse(declared: DeclaredToolOrderCheck) -> std::result::Result<Self, String> {
        match (declared.tools, declared.before, declared.after) {
            (Some(tools), None, None) => Ok(Self::Subsequence(tools)),
            (None, Some(before), Some(after)) => Ok(Self::Pair { before, after }),
            (None, None, None) => Err("tool_order needs either 'tools' or a 'before'/'after' pair".to_string()),
            (None, Some(_), None) | (None, None, Some(_)) => {
                Err("tool_order's 'before' and 'after' must both be given, or neither".to_string())
            }
            (Some(_), _, _) => Err("tool_order accepts 'tools' or 'before'/'after', not both".to_string()),
        }
    }

    pub(super) fn declare(&self) -> DeclaredToolOrderCheck {
        match self {
            Self::Subsequence(tools) => DeclaredToolOrderCheck {
                tools: Some(tools.clone()),
                before: None,
                after: None,
            },
            Self::Pair { before, after } => DeclaredToolOrderCheck {
                tools: None,
                before: Some(before.clone()),
                after: Some(after.clone()),
            },
        }
    }
}

impl Serialize for ToolOrderCheck {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.declare().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ToolOrderCheck {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let declared = DeclaredToolOrderCheck::deserialize(deserializer)?;
        Self::parse(declared).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for ToolOrderCheck {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        DeclaredToolOrderCheck::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        DeclaredToolOrderCheck::json_schema(generator)
    }
}
