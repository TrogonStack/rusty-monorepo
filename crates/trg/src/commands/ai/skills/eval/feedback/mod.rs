mod init;
mod label;
mod list;
mod validate;

use crate::exit_code::ExitCode;
use crate::fs::FileSystem;
use clap::{Args, Subcommand};

pub use init::FeedbackInitArgs;
pub use label::FeedbackLabelArgs;
pub use list::FeedbackListArgs;
pub use validate::FeedbackValidateArgs;

#[derive(Args)]
pub struct FeedbackArgs {
    #[command(subcommand)]
    pub command: FeedbackCommands,
}

#[path = "mod_types/__type_1_feedbackcommands.rs"]
mod __type_1_feedbackcommands;
pub use self::__type_1_feedbackcommands::FeedbackCommands;

impl FeedbackArgs {
    pub fn handle(self, _fs: &impl FileSystem) -> ExitCode {
        match self.command {
            FeedbackCommands::Init(args) => args.handle(),
            FeedbackCommands::List(args) => args.handle(),
            FeedbackCommands::Validate(args) => args.handle(),
            FeedbackCommands::Label(args) => args.handle(),
        }
    }
}

#[cfg(test)]
pub(crate) mod testutil;
