use std::ffi::OsString;

use clap::{Args, Subcommand};

#[derive(Subcommand)]
pub enum GitCommands {
    /// Git signing over SSH
    Ssh {
        #[command(subcommand)]
        command: SshCommands,
    },
}

#[path = "git_types/__type_1_sshcommands.rs"]
mod __type_1_sshcommands;
pub use self::__type_1_sshcommands::SshCommands;

#[path = "git_types/__type_2_signargs.rs"]
mod __type_2_signargs;
pub use self::__type_2_signargs::SignArgs;
