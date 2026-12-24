#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What `trg git ssh sign` was asked to do with the arguments git gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    Sign(Result<SignRequest, RequestError>),
    /// Every other `ssh-keygen -Y` mode, which is `ssh-keygen`'s to answer.
    Passthrough(Vec<OsString>),
}
