#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What every subcommand needs whatever it addresses.
#[derive(Args)]
pub struct CommonArgs {
    /// The `[secrets.backends.<name>]` entry to address
    #[arg(long)]
    pub backend: String,

    /// Output format. For `get`, whose result is the secret itself, `json`
    /// carries the value in the document exactly as `text` writes it to
    /// stdout; neither is the safer one to log.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,
}
