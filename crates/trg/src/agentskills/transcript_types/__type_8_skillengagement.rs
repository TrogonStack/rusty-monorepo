#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkillEngagement {
    NativeSkillTool,
    StagedPathReference,
    NotEngaged,
    NotObservable,
}

impl SkillEngagement {
    pub fn describe(self) -> &'static str {
        match self {
            Self::NativeSkillTool => "the runner invoked its native skill tool",
            Self::StagedPathReference => "the transcript references the staged skill directory",
            Self::NotEngaged => "no skill invocation or staged skill path appears in the transcript",
            Self::NotObservable => "this runner does not report skill engagement",
        }
    }

    pub fn engaged(self) -> Option<bool> {
        match self {
            Self::NativeSkillTool | Self::StagedPathReference => Some(true),
            Self::NotEngaged => Some(false),
            Self::NotObservable => None,
        }
    }
}
