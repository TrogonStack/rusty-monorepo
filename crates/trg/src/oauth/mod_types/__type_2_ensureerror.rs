#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum EnsureError {
    /// Reported bare, and separately from [`EnsureError::Auth`], because the
    /// backend refusing a token is not an OAuth problem and naming it one sends
    /// the reader to re-authorize the wrong service.
    #[error("{0}")]
    Storage(String),

    #[error("OAuth: {0}")]
    Auth(#[from] AuthError),

    #[error("OAuth: {0}")]
    Flow(#[from] FlowError),

    /// The credential is stored but cannot produce an access token, so the
    /// first request would be refused and the host would only see the
    /// connection close. Names the command that fixes it.
    #[error(
        "OAuth credentials for `{server}` could not be refreshed ({cause}). \
         Run `trg mcp auth login --server {quoted}` to re-authorize"
    )]
    Unusable {
        server: String,
        quoted: String,
        #[source]
        cause: Box<AuthError>,
    },

    /// An access token could not be had for a reason that says nothing about
    /// the credential, such as the network being down. Re-authorizing would not
    /// help, so no command is suggested.
    #[error("could not refresh access token for `{server}`: {cause}")]
    TokenUnavailable {
        server: String,
        #[source]
        cause: Box<AuthError>,
    },

    #[error("OAuth completed but credentials are missing from the secrets backend, refusing to start")]
    MissingAfterFlow,

    #[error("OAuth login required; run `trg mcp auth login --server {quoted}`")]
    LoginRequired { quoted: String },

    /// The commands that only read or delete stored credentials never reach the
    /// endpoint, so no endpoint is resolved for them. Reaching this means a
    /// command that does reach one was wired as though it did not.
    #[error("no endpoint was resolved for `{0}`")]
    NoEndpoint(String),
}

impl EnsureError {
    pub fn error_type(&self) -> &'static str {
        match self {
            Self::Storage(_) => "storage_error",
            Self::Auth(error) => auth_error_type(error),
            Self::Flow(error) => error.error_type(),
            Self::Unusable { .. } => "credentials_unusable",
            Self::TokenUnavailable { .. } => "token_unavailable",
            Self::MissingAfterFlow => "missing_after_flow",
            Self::LoginRequired { .. } => "login_required",
            Self::NoEndpoint(_) => "no_endpoint",
        }
    }
}

impl EnsureError {
    pub fn unusable(server: &str, cause: AuthError) -> Self {
        Self::Unusable {
            server: server.to_string(),
            quoted: quote_for_shell(server),
            cause: Box::new(cause),
        }
    }
}

impl EnsureError {
    /// What failing to get an access token for `server` means: a rejected
    /// credential is [`EnsureError::Unusable`] and says to log in again, anything
    /// else is [`EnsureError::TokenUnavailable`] and does not.
    pub fn for_failed_token(server: &str, cause: AuthError) -> Self {
        if credential_is_rejected(&cause) {
            Self::unusable(server, cause)
        } else {
            Self::TokenUnavailable {
                server: server.to_string(),
                cause: Box::new(cause),
            }
        }
    }
}
