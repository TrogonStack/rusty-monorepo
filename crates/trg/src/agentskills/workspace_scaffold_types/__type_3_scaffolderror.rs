#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Error)]
pub enum ScaffoldError {
    #[error(
        "case declares a workspace scaffold '{script}', which runs author-supplied code as you; \
         pass --allow-scaffold to run it"
    )]
    Withheld { script: String },
    #[error("workspace scaffold '{script}' could not be run: {source}")]
    Unreadable {
        script: String,
        #[source]
        source: std::io::Error,
    },
    #[error("workspace scaffold '{script}' failed{}{}", exit_detail(*exit_code), stderr_detail(stderr))]
    Rejected {
        script: String,
        exit_code: Option<i32>,
        stderr: String,
    },
}
