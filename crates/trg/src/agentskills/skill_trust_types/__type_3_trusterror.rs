#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TrustError {
    #[error(
        "skill directory '{dir}' is outside this working tree, and running it lets its author \
         decide what an agent does as you; nothing here can ask, so pass --trust-skill to say \
         you have read it"
    )]
    NothingToAsk { dir: String },
    #[error("skill directory '{dir}' was not trusted")]
    Declined { dir: String },
}
