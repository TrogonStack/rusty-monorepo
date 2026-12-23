use clap::Args;

use crate::agentskills::settings::config_scope::ConfigScope;
use crate::output::OutputFormat;

/// The flags every `config` subcommand takes.
#[derive(Args, Clone, Copy, Debug)]
pub struct CommonArgs {
    /// Use the project config file (.config/trg/config.toml)
    #[arg(short = 'l', long, conflicts_with = "global")]
    pub local: bool,

    /// Use the global config file
    #[arg(short = 'g', long)]
    pub global: bool,

    #[arg(
        long,
        value_enum,
        default_value_t = OutputFormat::Text,
        help = "Render the result for a person or as a machine-readable document"
    )]
    pub output_format: OutputFormat,
}

impl CommonArgs {
    /// The file the flags select, or `None` when neither was given.
    pub fn selected_scope(&self) -> Option<ConfigScope> {
        if self.global {
            Some(ConfigScope::Global)
        } else if self.local {
            Some(ConfigScope::Local)
        } else {
            None
        }
    }

    /// The file a command writes to: the project's unless told otherwise.
    pub fn write_scope(&self) -> ConfigScope {
        self.selected_scope().unwrap_or(ConfigScope::Local)
    }

    pub fn is_json(&self) -> bool {
        self.output_format.is_json()
    }
}
