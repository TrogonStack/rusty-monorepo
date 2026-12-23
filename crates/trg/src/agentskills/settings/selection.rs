use clap::Args;

/// The flag that lets a command skip config files altogether.
#[derive(Args, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConfigSelection {
    /// Ignore the global and project config files and use built-in defaults
    #[arg(long)]
    pub no_config: bool,
}
