#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        options_struct_without_default,
        reason = "Replay requires an explicit content-capture and trace replay policy; an implicit default could export content or duplicate traces"
    )
)]
pub struct ReplayOptions {
    pub traced_runs: TracedRuns,
    pub content: ContentCapture,
    /// The span of the command doing the export, which the replayed suite links to.
    pub exported_from: Option<SpanReference>,
}
