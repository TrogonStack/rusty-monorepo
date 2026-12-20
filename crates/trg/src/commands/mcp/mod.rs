mod auth;
mod call;
mod client;
mod list;
mod proxy;
mod search;
mod serve;

pub use call::CallArgs;
pub use list::{list, ListArgs};
pub use proxy::ProxyArgs;
pub use search::SearchArgs;
pub use serve::{ServeArgs, ServeCommand};

use crate::wiring::WireError;

use clap::Subcommand;

use crate::exit_code::ExitCode;
use auth::AuthCommands;
use proxy::{refuse_over_stdio, run_mcp_daemon, ProxyError};

use crate::config::ResolvedMcpServer;
use crate::oauth::EnsureError;
use crate::secrets::{Backend, SecretPath};

/// The endpoint and credential store selected for one configured MCP server.
pub struct McpContext {
    pub server_name: String,
    pub backend: Backend,
    pub cred_path: SecretPath,
    /// The pre-`machine_id` shared path, for the OAuth credential store to
    /// fall back onto when `cred_path` is empty. `None` when the backend has
    /// no such second layout to fall back to.
    pub fallback: Option<SecretPath>,
    /// Absent for the commands that only touch stored credentials. Resolving
    /// one can mean reading a secrets backend, and `auth logout` is the
    /// documented way out of a broken credential, so it must not depend on a
    /// backend being reachable to run.
    profile: Option<ResolvedMcpServer>,
}

impl McpContext {
    pub fn with_endpoint(
        server_name: String,
        backend: Backend,
        cred_path: SecretPath,
        fallback: Option<SecretPath>,
        profile: ResolvedMcpServer,
    ) -> Self {
        Self {
            server_name,
            backend,
            cred_path,
            fallback,
            profile: Some(profile),
        }
    }

    pub fn credentials_only(
        server_name: String,
        backend: Backend,
        cred_path: SecretPath,
        fallback: Option<SecretPath>,
    ) -> Self {
        Self {
            server_name,
            backend,
            cred_path,
            fallback,
            profile: None,
        }
    }

    pub fn endpoint(&self) -> Result<&ResolvedMcpServer, EnsureError> {
        self.profile
            .as_ref()
            .ok_or_else(|| EnsureError::NoEndpoint(self.server_name.clone()))
    }
}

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

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
fn emit_proxy_err(e: ProxyError) -> ExitCode {
    eprintln!("{e}");
    ExitCode::Failed
}

/// Report a failure that happened before [`McpCommands::handle`] could run.
///
/// Config and the backend are resolved in `main`, so a proxy can be dead before
/// it owns anything. To the editor that spawned it those failures look exactly
/// like the ones the bridge reports, and they need the same channel.
///
/// Only the proxy gets that treatment. Every other subcommand is typed by a
/// person who is already looking at stderr.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
pub async fn report_startup_failure(command: &McpCommands, error: &WireError) -> ExitCode {
    if let McpCommands::Call(args) = command {
        eprintln!("{}: could not prepare MCP server ({})", args.server, error.error_type());
        return ExitCode::Failed;
    }
    eprintln!("{error}");
    if let McpCommands::Proxy(args) = command {
        refuse_over_stdio(args.server.trim(), error).await;
    }
    ExitCode::Failed
}

#[cfg(test)]
mod tests;
