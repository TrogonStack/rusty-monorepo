#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Resolved server profile for MCP `proxy`.
#[derive(Debug, Clone)]
pub struct ResolvedMcpServer {
    /// The `[secrets.backends]` entry this server addresses, if it names one.
    pub secrets: Option<String>,
    pub url: SecretString,
    pub transport: Option<String>,
    pub max_disconnected_time: Option<u64>,
    pub initial_retry_interval: Option<u64>,
    pub override_protocol_version: Option<String>,
    pub http_headers: HashMap<HeaderName, SecretString>,
}
