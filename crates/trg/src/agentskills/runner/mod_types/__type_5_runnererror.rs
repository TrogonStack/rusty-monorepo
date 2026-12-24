#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Error, Debug)]
pub enum RunnerError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON parsing error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("scenario '{0}' is not supported by this runner")]
    UnsupportedScenario(String),

    #[error("failed to spawn '{program}': {source}")]
    Spawn { program: String, source: std::io::Error },

    #[error("'{program}' produced invalid output: {detail}")]
    InvalidOutput { program: String, detail: String },

    #[error("'{program}' produced invalid output: {detail}")]
    InvalidOutputSource {
        program: String,
        detail: String,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}
