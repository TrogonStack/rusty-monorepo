#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One value's address, in whichever vocabulary its backend speaks.
///
/// There are three vocabularies, each with a spelling of its own: `--path`
/// with `--key`, `--ref`, or `--secret`. `clap` is what keeps them apart, so
/// a half-written or blended address is refused before any of this runs:
/// `--path` and `--key` require each other, and `--ref` and `--secret` conflict
/// with every other address flag, as does `--name`, which takes the place of
/// all of them. What clap cannot know is which vocabulary the named backend
/// speaks, since that is declared in the config rather than typed on the
/// command line. [`SecretVar::resolve_at`] settles that, which is the same
/// call config load makes, so the two surfaces cannot drift on what they
/// accept.
#[derive(Args)]
pub struct AddressArgs {
    /// The entry within that backend, relative to its configured prefix.
    /// Given together with `--key`
    #[arg(
        long,
        requires = "key",
        conflicts_with_all = ["reference", "secret", "name"],
        required_unless_present_any = ["reference", "secret", "name"]
    )]
    pub path: Option<String>,

    /// The field within that entry. Given together with `--path`
    #[arg(long, requires = "path", conflicts_with_all = ["reference", "secret", "name"])]
    pub key: Option<String>,

    /// A 1Password secret reference, as `Copy Secret Reference` yields it
    #[arg(
        long = "ref",
        value_name = "op://...",
        conflicts_with_all = ["path", "key", "secret", "name"]
    )]
    pub reference: Option<String>,

    /// The id of a Secret Manager secret, which holds one value and so has no
    /// `--key`
    #[arg(
        long,
        value_name = "SECRET_ID",
        conflicts_with_all = ["path", "key", "reference", "name"]
    )]
    pub secret: Option<String>,
}

impl AddressArgs {
    /// The address the flags spell, or `None` when none was given, which clap
    /// only allows when `--name` stands in for it.
    pub(super) fn raw_address(&self) -> Option<RawAddress> {
        address_from_flags(
            self.path.as_deref(),
            self.key.as_deref(),
            self.reference.as_deref(),
            self.secret.as_deref(),
        )
    }
}
