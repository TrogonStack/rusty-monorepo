use std::path::Path;

use crate::commands::mcp::McpContext;
use crate::config;
use crate::secrets::{vars, CredentialPathError, Registry, ServerBackendError, VarFetchError};

#[derive(Debug, thiserror::Error)]
pub enum WireError {
    #[error("{0}")]
    Config(#[from] config::ConfigError),

    #[error("{0}")]
    Backend(#[from] ServerBackendError),

    #[error("{0}")]
    CredentialPath(#[from] CredentialPathError),

    #[error("{0}")]
    VarFetch(#[from] VarFetchError),
}

impl WireError {
    pub fn error_type(&self) -> &'static str {
        match self {
            Self::Config(error) => error.error_type(),
            Self::Backend(_) => "secrets_backend",
            Self::CredentialPath(_) => "credential_path",
            Self::VarFetch(error) => error.error_type(),
        }
    }
}

/// Resolve everything `trg mcp` depends on. This is the only place that reads
/// config or picks a secrets backend.
///
/// The config is read in two steps with the backend reads in between, so the
/// file is parsed and validated before anything needs to be reachable, and
/// only a server that actually declares a `{ backend = ... }` var pays for one.
///
/// Where the endpoint sits behind such a var, resolving it is a network read,
/// and `auth logout` is the documented way out of a credential that will not
/// load. So the commands that only touch stored credentials stop before the
/// fetch: an unreachable backend takes the proxy down without also taking down
/// the command that recovers from it.
pub async fn wire_mcp(
    config_path: &Path,
    server_name: &str,
    needs_endpoint: bool,
) -> Result<McpContext, Box<WireError>> {
    let pending = config::load_mcp(config_path, server_name).map_err(WireError::from)?;
    wire_server(server_name.to_owned(), pending, needs_endpoint).await
}

pub(crate) async fn wire_server(
    server_name: String,
    pending: config::PendingMcp,
    needs_endpoint: bool,
) -> Result<McpContext, Box<WireError>> {
    let registry = Registry::new(pending.secrets.clone());

    let backend = registry
        .for_server(&server_name, pending.server_secrets())
        .map_err(WireError::from)?;
    let cred_path = backend.credential_path(&server_name).map_err(WireError::from)?;
    let fallback = backend.shared_credential_path(&server_name).map_err(WireError::from)?;

    if !needs_endpoint {
        return Ok(McpContext::credentials_only(server_name, backend, cred_path, fallback));
    }

    let fetched = vars::fetch(&registry, &pending.secret_vars())
        .await
        .map_err(WireError::from)?;
    let loaded = pending.finish(&fetched).map_err(WireError::from)?;

    Ok(McpContext::with_endpoint(
        server_name,
        backend,
        cred_path,
        fallback,
        loaded.server,
    ))
}
