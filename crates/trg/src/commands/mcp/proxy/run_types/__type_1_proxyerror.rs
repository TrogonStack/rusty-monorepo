#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("remote MCP transport configuration: {0}")]
    TransportCfg(#[from] TransportBuildError),

    #[error("remote MCP transport closed: {0}")]
    RemoteClosed(String),

    #[error("local stdio MCP transport closed: {0}")]
    LocalClosed(String),

    #[error("{0}")]
    Ensure(#[from] EnsureError),
}

impl ProxyError {
    pub(super) fn error_type(&self) -> &'static str {
        match self {
            Self::TransportCfg(_) => "transport_config",
            Self::RemoteClosed(_) => "remote_closed",
            Self::LocalClosed(_) => "local_closed",
            Self::Ensure(error) => error.error_type(),
        }
    }
}
