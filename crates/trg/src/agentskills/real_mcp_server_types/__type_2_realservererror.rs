#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum RealServerError {
    #[error(
        "recording against a real MCP server ('{command}') starts it as you, outside anything a run confines; \
         pass --allow-real-mcp-server to start it"
    )]
    NotGranted { command: String },
}
