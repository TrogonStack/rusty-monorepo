#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which of a run's caps stopped it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunCap {
    ToolCalls(MaxToolCalls),
    Turns(MaxTurns),
}

impl RunCap {
    pub fn failure_kind(self) -> &'static str {
        match self {
            Self::ToolCalls(_) => FAILURE_KIND_TOOL_CALL_CAP,
            Self::Turns(_) => FAILURE_KIND_TURN_CAP,
        }
    }
}
