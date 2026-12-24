#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `[mcp.servers.<name>]` entry as `trg mcp list` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedMcpServer {
    pub name: String,
    /// The configured URL without userinfo, query or fragment, and with every
    /// var reference left as `${name}`: nothing is resolved for display.
    pub url: String,
    /// The `[secrets.backends]` entry holding this server's OAuth credentials.
    pub secrets: Option<String>,
    /// A header named `Authorization` is configured, so OAuth is never used.
    pub static_authorization: bool,
}
