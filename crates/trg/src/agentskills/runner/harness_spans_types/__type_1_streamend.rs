#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How a harness's stdout stopped, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamEnd {
    /// The harness exited on its own.
    Exited(SystemTime),
    /// The run's time limit killed the harness.
    TimedOut(SystemTime),
    /// One of the run's caps on tool calls or turns killed the harness.
    CapReached(SystemTime),
}

impl StreamEnd {
    pub(super) fn at(self) -> SystemTime {
        match self {
            Self::Exited(at) | Self::TimedOut(at) | Self::CapReached(at) => at,
        }
    }

    pub(super) fn unfinished(self) -> StepFailure {
        match self {
            Self::Exited(_) => StepFailure::Unfinished,
            Self::TimedOut(_) => StepFailure::TimedOut,
            Self::CapReached(_) => StepFailure::BudgetExhausted,
        }
    }
}
