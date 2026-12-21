use clap::Args;

use super::command::ServeCommand;
use crate::config::LoopbackAddr;

/// `trg mcp serve`: run the gateway, or manage it as a LaunchAgent.
#[derive(Args, Debug, Clone)]
pub struct ServeArgs {
    /// The loopback address to listen on, instead of `[mcp.serve].listen`.
    #[arg(long, global = true, value_name = "ADDR")]
    pub listen: Option<LoopbackAddr>,

    #[command(subcommand)]
    pub command: Option<ServeCommand>,
}
