use crate::oauth::EnsureError;
use crate::wiring::WireError;

/// Why a request could not be answered from the upstream.
///
/// What it says is sent to the host as the text of a JSON-RPC error, so each
/// message names the command that fixes it where there is one, the same words
/// `trg mcp proxy` answers its host with.
#[derive(Debug, thiserror::Error)]
pub(super) enum UpstreamError {
    #[error("{0}")]
    Wire(#[from] Box<WireError>),

    #[error("{0}")]
    Credentials(#[from] EnsureError),

    #[error("{what} for `{server}` is not usable: {cause}")]
    Endpoint {
        server: String,
        what: String,
        #[source]
        cause: Box<dyn std::error::Error + Send + Sync>,
    },

    #[error("`{0}` rejected the request and no OAuth credentials are in use for it, so check the Authorization header configured for it")]
    StaticCredentialRejected(String),

    #[error("could not reach `{server}`: {cause}")]
    Unreachable {
        server: String,
        #[source]
        cause: reqwest::Error,
    },
}

impl UpstreamError {
    /// Whether signing in is what would fix it.
    pub(super) fn needs_login(&self) -> bool {
        matches!(
            self,
            Self::Credentials(EnsureError::Unusable { .. } | EnsureError::LoginRequired { .. })
        )
    }

    pub(super) fn error_type(&self) -> &'static str {
        match self {
            Self::Wire(error) => error.error_type(),
            Self::Credentials(error) => error.error_type(),
            Self::Endpoint { .. } => "invalid_endpoint",
            Self::StaticCredentialRejected(_) => "upstream_unauthorized",
            Self::Unreachable { .. } => "upstream_unreachable",
        }
    }
}
