#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One access to the secrets backend holding a server's OAuth credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CredentialAccess {
    Load,
    Save,
    Clear,
    CheckShared,
}

impl CredentialAccess {
    pub(super) fn span_name(self) -> &'static str {
        match self {
            Self::Load => "load credentials",
            Self::Save => "save credentials",
            Self::Clear => "clear credentials",
            Self::CheckShared => "check shared_credentials",
        }
    }

    pub(crate) async fn traced<T>(
        self,
        server: &str,
        work: impl Future<Output = Result<T, AuthError>>,
    ) -> Result<T, AuthError> {
        let span = tracing::info_span!(
            "oauth credentials",
            "otel.name" = self.span_name(),
            "otel.status_code" = Empty,
            { MCP_SERVER_NAME } = server,
            { ERROR_TYPE } = Empty,
        );
        let result = work.instrument(span.clone()).await;
        if let Err(error) = &result {
            record_error(&span, auth_error_type(error));
        }
        result
    }
}
