#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Subcommand)]
pub enum FeedbackCommands {
    /// Scaffold empty feedback.json for every run in a report bundle
    Init(FeedbackInitArgs),
    /// List runs that still need human review
    List(FeedbackListArgs),
    /// Schema-validate all feedback.json files in a report bundle
    Validate(FeedbackValidateArgs),
    /// Record a human verdict on one graded assertion
    Label(FeedbackLabelArgs),
}
