#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The client every OAuth HTTP request rmcp makes goes through, one HTTP
/// client span per request.
#[derive(Clone)]
pub struct OAuthHttp(pub(super) Arc<dyn OAuthHttpClient>);

impl OAuthHttp {
    /// rmcp's default client, traced.
    pub fn traced() -> Result<Self, AuthError> {
        Ok(Self(Arc::new(TracedOAuthHttpClient {
            inner: Box::new(default_oauth_http_client()?),
        })))
    }

    pub(crate) fn client(&self) -> Arc<dyn OAuthHttpClient> {
        self.0.clone()
    }
}
