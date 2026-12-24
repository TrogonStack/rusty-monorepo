#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A usage field whose value the harness wrote in a shape that is not a token count.
///
/// Kept apart from the counts because it is not one: it is the harness contradicting its
/// own record, and the run it belongs to reports a count short by whatever the value was
/// supposed to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableUsageField {
    pub(super) harness: Runner,
    pub(super) field: &'static str,
    pub(super) found: String,
}

impl UnreadableUsageField {
    /// What the run says about this field, in the same run-level `warnings` channel that
    /// already carries every other anomaly which cannot fail a run on its own.
    ///
    /// Names the value it found, because the operator's next move is to read the harness's
    /// own transcript for the run, and a warning saying only that a field was unreadable
    /// would send them there without telling them what to look for.
    pub fn warning(&self) -> String {
        format!(
            "the {} harness reported usage.{} as {}, which is not a token count, so this run reports no {} and every total over it is short by whatever that value meant",
            self.harness.display_name(),
            self.field,
            self.found,
            self.field
        )
    }
}
