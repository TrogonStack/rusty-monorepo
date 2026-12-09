//! `trg mcp proxy`: stdio MCP bridge backed by RMCP streamable-http transport.

mod cli;
mod run;
mod telemetry;

pub use cli::ProxyArgs;
pub use run::{refuse_over_stdio, run_mcp_daemon, ProxyError};

pub(super) use run::{
    authorized_client, credentials, default_http_client, streamable_http_config, TransportBuildError,
};
