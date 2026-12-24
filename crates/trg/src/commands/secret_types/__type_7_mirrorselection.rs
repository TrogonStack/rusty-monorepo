#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args)]
pub struct MirrorSelection {
    /// A mirror to run, by the name it is declared under. Repeat to run more.
    /// All of them when none is given
    #[arg(long = "name", value_name = "NAME")]
    pub names: Vec<String>,

    /// Output format. Neither carries a value, only what each target did
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,
}
