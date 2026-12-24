#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether telemetry describes work as it happened or was rebuilt from a report
/// bundle afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Provenance {
    Live,
    Replayed,
}

impl Provenance {
    /// The `trg.eval.replayed` value, present only on a replay so live telemetry
    /// stays exactly as it was.
    pub(crate) fn replayed(self) -> Option<bool> {
        (self == Self::Replayed).then_some(true)
    }
}
