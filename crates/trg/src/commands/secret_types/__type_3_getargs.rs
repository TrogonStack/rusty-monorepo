#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args)]
pub struct GetArgs {
    /// A secret declared under `[secrets.vars.<name>]`, read with the address
    /// and fallbacks it declares. Takes the place of every address flag
    #[arg(long, value_name = "NAME", value_parser = SecretName::parse)]
    pub name: Option<SecretName>,

    /// The `[secrets.backends.<name>]` entry to address
    #[arg(long, required_unless_present = "name", conflicts_with = "name")]
    pub backend: Option<String>,

    /// Output format. `json` carries the value in the document exactly as
    /// `text` writes it to stdout; neither is the safer one to log.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,

    #[command(flatten)]
    pub address: AddressArgs,

    /// Another address to read when this one cannot answer, written as the
    /// inline table a config holds, for example `'{ backend = "op", ref =
    /// "op://<vault>/<item>/<field>" }'`. Repeat to add more, tried in order.
    /// Which backend answered is reported on stderr, never on stdout.
    #[arg(long = "fallback", value_name = "TABLE", value_parser = parse_fallback, conflicts_with = "name")]
    pub fallbacks: Vec<RawSecretVar>,
}

impl GetArgs {
    pub(super) fn raw(&self) -> Option<RawSecretVar> {
        Some(RawSecretVar::new(self.backend.clone()?, self.address.raw_address()?))
    }
}
