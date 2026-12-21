use clap::Subcommand;

use super::format::ServeOutput;

#[derive(Subcommand, Debug, Clone, Copy)]
pub enum ServeCommand {
    /// Write the macOS LaunchAgent that keeps the gateway running, and load it.
    Install(ServeOutput),

    /// Unload the LaunchAgent and remove it.
    Uninstall(ServeOutput),

    /// Ask the running gateway which servers it knows.
    Status(ServeOutput),
}
