use clap::Args;

use crate::output::OutputFormat;

/// The rendering choice every runnable command offers.
#[derive(Args, Debug, Clone, Copy)]
pub struct ServeOutput {
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,
}
