use std::error::Error;

use rmcp::model::{ClientConfig, ProtocolVersion};
use rmcp::service::{ClientInitializeError, RunningService, ServiceError};
use rmcp::transport::streamable_http_client::{HttpStatusError, StreamableHttpError};
use rmcp::transport::{DynamicTransportError, StreamableHttpClientTransport};
use rmcp::{RoleClient, ServiceExt};

use super::proxy::{authorized_client, credentials, default_http_client, streamable_http_config, TransportBuildError};
use super::McpContext;
use crate::config::ConfigError;
use crate::oauth::{EnsureError, Reuse};
use crate::wiring::WireError;

#[derive(Debug, thiserror::Error)]
pub(super) enum ToolClientError {
    #[error("invalid MCP configuration ({})", .0.error_type())]
    Config(#[from] ConfigError),
    #[error("could not prepare MCP server ({})", .0.error_type())]
    Resolve(#[from] Box<WireError>),
    #[error("could not configure MCP transport")]
    Transport(#[from] TransportBuildError),
    #[error("{}", auth_message(.0))]
    Authorize(#[from] EnsureError),
    #[error("MCP initialization failed: {}", initialize_message(.0))]
    Initialize(#[source] Box<ClientInitializeError>),
    #[error("MCP request failed: {}", request_message(.0))]
    Request(#[from] ServiceError),
    #[error("MCP discovery timed out")]
    Timeout(#[from] tokio::time::error::Elapsed),
}

impl From<ClientInitializeError> for ToolClientError {
    fn from(error: ClientInitializeError) -> Self {
        Self::Initialize(Box::new(error))
    }
}

// Transport errors may hold the full endpoint, headers or response body.
fn auth_message(error: &EnsureError) -> String {
    match error {
        EnsureError::LoginRequired { quoted } | EnsureError::Unusable { quoted, .. } => {
            format!("OAuth login required; run `trg mcp auth login --server {quoted}`")
        }
        _ => format!("MCP authentication failed ({})", error.error_type()),
    }
}

fn transport_message(error: &DynamicTransportError) -> String {
    let mut cause: Option<&(dyn Error + 'static)> = Some(error.error.as_ref());
    while let Some(current) = cause {
        let status = if let Some(StreamableHttpError::HttpStatus(http)) =
            current.downcast_ref::<StreamableHttpError<reqwest::Error>>()
        {
            Some(http.status)
        } else if let Some(http) = current.downcast_ref::<HttpStatusError>() {
            Some(http.status)
        } else {
            current
                .downcast_ref::<reqwest::Error>()
                .and_then(reqwest::Error::status)
                .map(|s| s.as_u16())
        };
        if let Some(status) = status {
            return format!("HTTP {status}");
        }
        cause = current.source();
    }
    "transport error".to_owned()
}

fn initialize_message(error: &ClientInitializeError) -> String {
    match error {
        error if error.is_authorization_required() => "authorization required".to_owned(),
        ClientInitializeError::TransportError { error, .. } => transport_message(error),
        ClientInitializeError::JsonRpcError(error) => format!("JSON-RPC error {}", error.code.0),
        ClientInitializeError::LegacyFallbackFailed { fallback, .. } => initialize_message(fallback),
        ClientInitializeError::ConnectionClosed(_) => "connection closed".to_owned(),
        _ => "protocol negotiation failed".to_owned(),
    }
}

fn request_message(error: &ServiceError) -> String {
    match error {
        error if error.is_authorization_required() => "authorization required".to_owned(),
        ServiceError::McpError(error) => format!("JSON-RPC error {}", error.code.0),
        ServiceError::TransportSend(error) => transport_message(error),
        ServiceError::Cancelled { .. } => "request cancelled".to_owned(),
        ServiceError::ListPaginationExceeded { .. }
        | ServiceError::Timeout { .. }
        | ServiceError::TransportClosed
        | ServiceError::UnexpectedResponse => error.to_string(),
        _ => "protocol error".to_owned(),
    }
}

pub(super) type Client = RunningService<RoleClient, ClientConfig>;

// rmcp defaults to `ProtocolVersion::LATEST`, a revision without `initialize`. Servers that
// do not know it, such as mcp.datadoghq.com, refuse the handshake with -32022.
fn handshake() -> ClientConfig {
    ClientConfig::default().with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE)
}

pub(super) async fn connect(ctx: &McpContext) -> Result<Client, ToolClientError> {
    let config = streamable_http_config(ctx.endpoint()?)?;
    let outcome = credentials(ctx, Reuse::ExistingOnly).await?;
    let authorized = authorized_client(&ctx.server_name, outcome).await?;
    Ok(match authorized {
        Some(client) => {
            handshake()
                .serve(StreamableHttpClientTransport::with_client(client, config))
                .await?
        }
        None => {
            handshake()
                .serve(StreamableHttpClientTransport::with_client(
                    default_http_client()?,
                    config,
                ))
                .await?
        }
    })
}
