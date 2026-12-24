#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What one run may spend in tool calls and turns, each unbounded when absent.
///
/// The pass-level [`CostCeiling`] only refuses runs it has not started yet, so a single
/// run that loops on a tool or floods its context spends without limit until the clock
/// ends it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCaps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<MaxToolCalls>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<MaxTurns>,
}

impl RunCaps {
    pub fn is_unbounded(&self) -> bool {
        self.tool_calls.is_none() && self.turns.is_none()
    }

    /// The cap a run that has made `tool_calls` tool calls over `turns` turns has gone past.
    pub fn crossed(self, tool_calls: ToolCallCount, turns: TurnCount) -> Option<RunCap> {
        if let Some(cap) = self.tool_calls.filter(|cap| tool_calls.get() > u64::from(cap.get())) {
            return Some(RunCap::ToolCalls(cap));
        }
        self.turns
            .filter(|cap| turns.get() > u64::from(cap.get()))
            .map(RunCap::Turns)
    }
}
