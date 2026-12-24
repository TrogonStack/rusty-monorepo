#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What to do with a credential that is already stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reuse {
    /// Trust it. Whether it still works is for the first request to find out.
    Accept,
    /// Use existing grants only. A shell tool request must never open a browser.
    ExistingOnly,
    /// Use it only if it yields an access token, refreshing if it has expired,
    /// and otherwise replace it by running the flow.
    Verify,
    /// Discard it and run the flow.
    Discard,
}
