#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why a rebuilt span is marked failed, as its low-cardinality `error.type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepFailure {
    /// The harness reported the tool call itself failed.
    ToolError,
    /// The turn the harness reported as failed.
    TurnFailed,
    /// The harness exited before the step reported finishing.
    Unfinished,
    /// The run's time limit killed the harness before the step reported finishing.
    TimedOut,
    /// A cap on the run's tool calls or turns killed the harness before the step
    /// reported finishing.
    BudgetExhausted,
}

impl StepFailure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ToolError => "tool_error",
            Self::TurnFailed => "turn_failed",
            Self::Unfinished => "unfinished",
            Self::TimedOut => "timeout",
            Self::BudgetExhausted => "budget_exhausted",
        }
    }
}
