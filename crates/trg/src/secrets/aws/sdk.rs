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

#[test]
fn only_commercial_credential_service_hosts_are_accepted() {
    for uri in [
        "https://sts.ap-south-1.amazonaws.com/",
        "https://portal.sso.eu-west-1.amazonaws.com/federation/credentials",
        "https://oidc.us-west-2.amazonaws.com/token",
    ] {
        assert!(credential_endpoint(uri), "rejecting legitimate endpoint {uri}");
    }
    for uri in [
        "http://sts.us-east-1.amazonaws.com/",
        "https://sts.us-east-1.amazonaws.com:443/",
        "https://portal.sso.eu-west-1.amazonaws.com.invalid/",
        "https://attacker@oidc.us-east-1.amazonaws.com/",
        "https://evil.sts.us-east-1.amazonaws.com/",
        "https://sts.invalid.amazonaws.com/",
        "https://s3.us-east-1.amazonaws.com/",
        "https://127.0.0.1/",
    ] {
        assert!(!credential_endpoint(uri), "unexpected endpoint {uri}");
    }
}
