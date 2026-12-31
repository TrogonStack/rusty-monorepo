use std::collections::HashMap;

use secrecy::SecretString;

use crate::commands::mcp::McpContext;
use crate::config::ResolvedMcpServer;
use crate::secrets::{Backend, SecretPath};

/// One server as the config would declare it, over a backend a test owns.
pub(in crate::commands::mcp::serve) struct Wired {
    pub(in crate::commands::mcp::serve) url: String,
    pub(in crate::commands::mcp::serve) backend: Backend,
    pub(in crate::commands::mcp::serve) path: SecretPath,
}

impl Wired {
    pub(super) fn context(&self, name: &str) -> McpContext {
        let profile = ResolvedMcpServer {
            secrets: None,
            url: SecretString::from(self.url.clone()),
            transport: None,
            max_disconnected_time: None,
            initial_retry_interval: None,
            override_protocol_version: None,
            http_headers: HashMap::new(),
        };
        McpContext::with_endpoint(name.to_owned(), self.backend.clone(), self.path.clone(), None, profile)
    }
}
