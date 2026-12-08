use rmcp::service::{ClientInitializeError, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{RoleClient, ServiceExt};

use super::proxy::{authorized_client, default_http_client, streamable_http_config, TransportBuildError};
use super::McpContext;
use crate::oauth::{EnsureError, Reuse};

#[derive(Debug, thiserror::Error)]
pub(super) enum ConnectError {
    #[error("{0}")]
    Configure(#[from] TransportBuildError),
    #[error("{0}")]
    Authorize(#[from] EnsureError),
    #[error("MCP initialization failed: {0}")]
    Initialize(#[from] ClientInitializeError),
}

pub(super) type Client = RunningService<RoleClient, ()>;

pub(super) async fn connect(ctx: &McpContext) -> Result<Client, ConnectError> {
    let config = streamable_http_config(ctx.endpoint()?)?;
    let (_, authorized) = authorized_client(ctx, Reuse::ExistingOnly).await?;
    Ok(match authorized {
        Some(client) => ().serve(StreamableHttpClientTransport::with_client(client, config)).await?,
        None => {
            ().serve(StreamableHttpClientTransport::with_client(
                default_http_client()?,
                config,
            ))
            .await?
        }
    })
}
