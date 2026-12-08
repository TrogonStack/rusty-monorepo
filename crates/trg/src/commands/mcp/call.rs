use clap::Args;
use rmcp::model::{CallToolRequestParams, JsonObject};
use std::io::stdin;

use super::client::{connect, ToolClientError};
use super::McpContext;
use crate::exit_code::ExitCode;
use crate::output::print_json;

#[derive(Args, Debug, Clone)]
pub struct CallArgs {
    /// Name of the configured MCP server.
    #[arg(long)]
    pub server: String,
    /// Exact name of the tool on this server.
    #[arg(long)]
    pub tool: String,
}

impl CallArgs {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(debug_remnants, reason = "call reports invalid input and failed requests on stderr")
    )]
    pub(super) async fn run(self, ctx: &McpContext) -> ExitCode {
        let arguments: JsonObject = match serde_json::from_reader(stdin().lock()) {
            Ok(arguments) => arguments,
            Err(error) => {
                eprintln!(
                    "expected one JSON object on stdin (line {}, column {})",
                    error.line(),
                    error.column()
                );
                return ExitCode::Failed;
            }
        };
        let mut client = match connect(ctx).await {
            Ok(client) => client,
            Err(error) => {
                eprintln!("{}: {error}", ctx.server_name);
                return ExitCode::Failed;
            }
        };
        let request = CallToolRequestParams::new(self.tool).with_arguments(arguments);
        let result = client.peer().call_tool(request).await;
        let _ = client.close().await;
        match result {
            Ok(result) => print_json(&result, ExitCode::from_success(!result.is_error.unwrap_or(false))),
            Err(error) => {
                eprintln!("{}: tools/call: {}", ctx.server_name, ToolClientError::Request(error));
                ExitCode::Failed
            }
        }
    }
}
