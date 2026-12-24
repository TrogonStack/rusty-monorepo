#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Where the token comes from. Exactly one is declared per backend.
#[derive(Clone, Debug)]
pub enum TokenSource {
    /// A file written by `bao login`, tilde-expanded at construction.
    File(PathBuf),
    /// A literal or `{ env = "..." }` declaration.
    Var(RawVarSource),
}
