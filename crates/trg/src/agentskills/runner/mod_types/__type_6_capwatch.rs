#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The caps a harness is killed for going past, read off its stdout as it runs. A cap the
/// harness enforces itself is left to the harness, so the run ends the way it chose to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapWatch {
    pub(super) runner: Runner,
    pub(super) caps: RunCaps,
}

impl CapWatch {
    pub fn of(runner: Runner, caps: RunCaps) -> Option<Self> {
        Self::unassisted(
            runner,
            RunCaps {
                turns: caps
                    .turns
                    .filter(|_| runner.support(HarnessControl::TurnCap).flag().is_none()),
                ..caps
            },
        )
    }

    /// Watches every cap, for a process that speaks `runner`'s stream but was handed none
    /// of the flags `runner` would enforce a cap through.
    pub fn unassisted(runner: Runner, caps: RunCaps) -> Option<Self> {
        (!caps.is_unbounded()).then_some(Self { runner, caps })
    }
}
