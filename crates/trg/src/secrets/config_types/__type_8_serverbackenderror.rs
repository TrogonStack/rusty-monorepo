#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
#[error("`[mcp.servers.{server}]` names `secrets = \"{backend}\"`, but {cause}")]
pub struct ServerBackendError {
    pub server: String,
    pub backend: String,
    #[source]
    pub cause: Box<BackendError>,
}
