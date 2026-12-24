#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Error, Debug)]
pub enum EvalError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON parsing error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Validation failed: {0}")]
    Validation(ValidationErrors),

    #[error("Validation failed: feedback: {0}")]
    Feedback(#[source] Box<super::super::feedback::FeedbackError>),
}

impl EvalError {
    /// Which kind of red this failure is, so a caller does not have to re-derive it.
    ///
    /// A validation failure is a finding about the thing being checked, and is the answer
    /// the check was asked for. Failing to read or parse the artifacts is not an answer at
    /// all: the check never reached the thing it was supposed to measure, so pointing
    /// anyone at the skill over it would be pointing them at something nothing looked at.
    pub fn reported_as(&self) -> ExitCode {
        match self {
            Self::Validation(_) | Self::Feedback(_) => ExitCode::GateFailed,
            Self::Io(_) | Self::Json(_) => ExitCode::InfrastructureFailure,
        }
    }
}
