mod common;
mod display;
mod edit;
mod environment;
mod get;
mod init;
mod list;
mod path;
mod report;
mod set;
mod unset;
mod validate;

use clap::{Args, Subcommand};

use crate::agentskills::settings::location::GlobalConfigLocation;
use crate::exit_code::ExitCode;

pub use common::CommonArgs;
use environment::Environment;
pub use get::GetArgs;
pub use init::InitArgs;
pub use set::SetArgs;
pub use unset::UnsetArgs;

/// Read and change the skills settings in the global and project config files
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: Option<ConfigCommand>,

    #[command(flatten)]
    pub list: CommonArgs,
}

#[derive(Subcommand)]
pub enum ConfigCommand {
    /// Show the effective settings, or one file's own
    #[command(visible_alias = "ls")]
    List(CommonArgs),
    /// Print one setting
    Get(GetArgs),
    /// Change one setting, keeping the file's comments
    Set(SetArgs),
    /// Remove one setting
    #[command(visible_aliases = ["rm", "delete"])]
    Unset(UnsetArgs),
    /// Create a commented starter file
    Init(InitArgs),
    /// Open the file in $VISUAL or $EDITOR, then validate it
    Edit(CommonArgs),
    /// Check the files for mistakes
    #[command(visible_alias = "check")]
    Validate(CommonArgs),
    /// Print where the files are
    Path(CommonArgs),
}

impl ConfigArgs {
    pub fn handle(self, global: &GlobalConfigLocation) -> ExitCode {
        let env = Environment::detect(global);
        match self.command {
            None => list::handle(&self.list, &env),
            Some(ConfigCommand::List(args)) => list::handle(&args, &env),
            Some(ConfigCommand::Get(args)) => args.handle(&env),
            Some(ConfigCommand::Set(args)) => args.handle(&env),
            Some(ConfigCommand::Unset(args)) => args.handle(&env),
            Some(ConfigCommand::Init(args)) => args.handle(&env),
            Some(ConfigCommand::Edit(args)) => edit::handle(&args, &env),
            Some(ConfigCommand::Validate(args)) => validate::handle(&args, &env),
            Some(ConfigCommand::Path(args)) => path::handle(&args, &env),
        }
    }
}

#[cfg(test)]
mod tests;
