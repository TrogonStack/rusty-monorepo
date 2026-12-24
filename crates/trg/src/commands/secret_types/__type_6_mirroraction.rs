#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Subcommand)]
pub enum MirrorAction {
    /// Write the targets
    Apply(MirrorSelection),
}
