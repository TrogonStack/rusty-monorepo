#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A mirror writes only when asked to, because the targets it overwrites are
/// the ones other things already read from. Without `apply` nothing is written
/// and each target reports what it would do.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct MirrorArgs {
    #[command(subcommand)]
    pub action: Option<MirrorAction>,

    #[command(flatten)]
    pub selection: MirrorSelection,
}

impl MirrorArgs {
    pub(super) fn apply(&self) -> bool {
        matches!(self.action, Some(MirrorAction::Apply(_)))
    }

    pub(super) fn selection(&self) -> &MirrorSelection {
        match &self.action {
            Some(MirrorAction::Apply(selection)) => selection,
            None => &self.selection,
        }
    }
}
