#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What `ssh-keygen -Y sign` is asked to do for one message.
pub struct AgentSigning<'a> {
    pub socket: &'a Path,
    pub namespace: &'a str,
    pub key_file: &'a Path,
    pub options: &'a [String],
    pub message: &'a [u8],
}
