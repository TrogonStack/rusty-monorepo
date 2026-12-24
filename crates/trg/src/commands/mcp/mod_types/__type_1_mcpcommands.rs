#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Subcommand)]
pub enum McpCommands {
    /// Bridge stdio JSON-RPC MCP to a configured remote MCP endpoint over HTTP.
    Proxy(ProxyArgs),

    /// Manage OAuth credentials stored for MCP servers.
    #[command(subcommand)]
    Auth(AuthCommands),

    /// List every configured MCP server and whether it is signed in.
    List(ListArgs),

    /// Find tools by name or description across configured MCP servers.
    Search(SearchArgs),

    /// Run one local HTTP gateway for every configured MCP server, or manage it
    /// as a LaunchAgent (`install`, `uninstall`, `status`).
    Serve(ServeArgs),

    /// Call a tool with a JSON object on stdin and write its MCP result as JSON.
    Call(CallArgs),
}

impl McpCommands {
    /// Select the server to wire. Inventory commands resolve their own set.
    pub fn server_name(&self) -> Option<&str> {
        match self {
            McpCommands::Proxy(args) => Some(args.server.trim()),
            McpCommands::Auth(cmd) => Some(cmd.server_name()),
            McpCommands::Call(args) => Some(args.server.trim()),
            McpCommands::List(_) | McpCommands::Search(_) | McpCommands::Serve(_) => None,
        }
    }

    /// Whether a single-server command reaches the server's endpoint, and so needs a
    /// resolved URL and headers. The two that only read or delete stored
    /// credentials do not, and skipping the resolution keeps them working when
    /// a var's backend is unreachable.
    pub fn needs_endpoint(&self) -> bool {
        match self {
            McpCommands::Proxy(_) | McpCommands::Call(_) => true,
            McpCommands::Auth(cmd) => cmd.needs_endpoint(),
            McpCommands::List(_) | McpCommands::Search(_) | McpCommands::Serve(_) => false,
        }
    }

    pub async fn handle(self, ctx: &McpContext) -> ExitCode {
        match self {
            McpCommands::Proxy(_) => match run_mcp_daemon(ctx).await {
                Ok(()) => ExitCode::Success,
                Err(e) => emit_proxy_err(e),
            },
            McpCommands::Auth(cmd) => cmd.handle(ctx).await,
            McpCommands::Call(args) => args.run(ctx).await,
            McpCommands::List(_) | McpCommands::Search(_) | McpCommands::Serve(_) => {
                unreachable!("list, search and serve operate on all servers")
            }
        }
    }
}
