#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default)]
pub struct GradeOptions {
    pub grader: GraderMode,
    pub grader_provider: JudgeProvider,
    pub grader_model: Option<String>,
    pub grader_command: Option<String>,
    pub grader_votes: JudgeVotes,
    pub strict: bool,
}
