#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// An OAuth step that is neither an HTTP request nor a store access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OAuthStep {
    DiscoverMetadata,
    RefreshAccessToken,
    Authorize,
    RegisterClient,
    ExchangeCode,
}

impl OAuthStep {
    pub(super) fn span_name(self) -> &'static str {
        match self {
            Self::DiscoverMetadata => "discover oauth_metadata",
            Self::RefreshAccessToken => "refresh access_token",
            Self::Authorize => "authorize mcp_server",
            Self::RegisterClient => "register oauth_client",
            Self::ExchangeCode => "exchange oauth_code",
        }
    }

    pub(crate) fn span(self, server: &str) -> Span {
        tracing::info_span!(
            "oauth step",
            "otel.name" = self.span_name(),
            "otel.status_code" = Empty,
            { MCP_SERVER_NAME } = server,
            { ERROR_TYPE } = Empty,
        )
    }
}
