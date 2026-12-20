use std::time::Duration;

/// The largest request body the gateway buffers. A JSON-RPC request is small,
/// and it is held whole so that it can be sent again after a refresh.
pub(super) const MAX_REQUEST_BODY: usize = 16 * 1024 * 1024;

pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// How long streams already open get to finish once a shutdown signal arrives.
/// A server-sent event stream has no natural end, so without a bound a stream
/// that a host holds open would keep the process alive forever.
pub(super) const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

pub(super) const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);

/// Headers that describe one connection rather than the message, and so are
/// not passed on (RFC 9110 section 7.6.1), plus the ones a proxy always sets
/// for itself.
pub(super) const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

pub(super) const LAUNCHD_LABEL: &str = "dev.trogonstack.trg-mcp-serve";

/// The header MCP uses to tie requests to one session.
pub(super) const SESSION_ID: &str = "mcp-session-id";

/// JSON-RPC's code for an error on the server's side.
pub(super) const INTERNAL_ERROR: i32 = -32603;
