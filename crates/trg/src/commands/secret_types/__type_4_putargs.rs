#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// `put` takes no `--ref`, because the only backend addressed that way is
/// read-only: there is no reference this command could act on.
///
/// The two vocabularies it does take are held apart as for [`AddressArgs`]:
/// `--path` and `--key` require each other and `--secret` conflicts with both,
/// and one of the two is required.
#[derive(Args)]
pub struct PutArgs {
    #[command(flatten)]
    pub common: CommonArgs,

    /// The entry within that backend, relative to its configured prefix.
    /// Given together with `--key`
    #[arg(
        long,
        requires = "key",
        conflicts_with = "secret",
        required_unless_present = "secret"
    )]
    pub path: Option<String>,

    /// The field within that entry. Given together with `--path`
    #[arg(long, requires = "path", conflicts_with = "secret")]
    pub key: Option<String>,

    /// The id of a Secret Manager secret, which holds one value and so has no
    /// `--key`
    #[arg(long, value_name = "SECRET_ID", conflicts_with_all = ["path", "key"])]
    pub secret: Option<String>,
}

impl PutArgs {
    pub(super) fn raw(&self) -> Result<RawSecretVar, String> {
        address_from_flags(self.path.as_deref(), self.key.as_deref(), None, self.secret.as_deref())
            .map(|address| RawSecretVar::new(self.common.backend.clone(), address))
            .ok_or_else(|| "give `--path` and `--key`, or `--secret`".to_string())
    }
}
