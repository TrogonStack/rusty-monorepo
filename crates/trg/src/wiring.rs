use std::path::Path;

use crate::secrets::{vars, CredentialPathError, Registry, ServerBackendError, VarFetchError};
use crate::{commands::mcp::McpContext, config};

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

/// `trg doctor` reads the config for the backends alone, since a config that
/// declares one before declaring anything that uses it is still a config this
/// command can answer about.
pub fn wire_secrets(config_path: &Path) -> Result<Registry, Box<WireError>> {
    let section = config::load_secrets(config_path).map_err(WireError::from)?;
    Ok(Registry::new(section))
}

/// Resolve one `[exec.<name>]` entry, the same two-step shape as `wire_mcp`:
/// the config is parsed and the entry located before a secrets backend needs
/// to be reachable.
pub async fn wire_exec(config_path: &Path, name: &str) -> Result<config::LoadedExec, Box<WireError>> {
    let pending = config::load_exec(config_path, name).map_err(WireError::from)?;
    let registry = Registry::new(pending.secrets.clone());
    let fetched = vars::fetch(&registry, &pending.secret_vars())
        .await
        .map_err(WireError::from)?;
    pending.finish(&fetched).map_err(|e| Box::new(WireError::from(e)))
}
