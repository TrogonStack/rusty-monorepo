//! Credential subclients (SSO, OIDC, AssumeRole) also resolve service-specific
//! endpoints from the environment and profile. Check their final destinations.
use super::AwsRegion;
use aws_smithy_http_client::{tls, Builder};
use aws_smithy_runtime_api::client::http::{
    http_client_fn, HttpClient, HttpConnector, HttpConnectorFuture, SharedHttpClient, SharedHttpConnector,
};
use aws_smithy_runtime_api::client::orchestrator::HttpRequest;
use aws_smithy_runtime_api::client::result::ConnectorError;

#[derive(Debug)]
struct CredentialConnector(SharedHttpConnector);

impl HttpConnector for CredentialConnector {
    fn call(&self, request: HttpRequest) -> HttpConnectorFuture {
        if !credential_endpoint(request.uri()) {
            return HttpConnectorFuture::new(async {
                Err(ConnectorError::user("unexpected AWS credential endpoint".into()))
            });
        }
        self.0.call(request)
    }
}

fn credential_endpoint(uri: &str) -> bool {
    let Ok(uri) = uri.parse::<http::Uri>() else {
        return false;
    };
    if uri.scheme_str() != Some("https") {
        return false;
    }
    let Some(host) = uri.authority().and_then(|a| a.as_str().strip_suffix(".amazonaws.com")) else {
        return false;
    };
    let Some((service, region)) = host.rsplit_once('.') else {
        return false;
    };
    matches!(service, "sts" | "portal.sso" | "oidc") && AwsRegion::parse(region).is_ok()
}

pub(super) fn credential_client() -> SharedHttpClient {
    let client = Builder::new()
        .tls_provider(tls::Provider::Rustls(tls::rustls_provider::CryptoMode::AwsLc))
        .build_https();
    http_client_fn(move |settings, components| {
        SharedHttpConnector::new(CredentialConnector(client.http_connector(settings, components)))
    })
}

#[cfg(test)]
#[path = "sdk_tests.rs"]
mod tests;
