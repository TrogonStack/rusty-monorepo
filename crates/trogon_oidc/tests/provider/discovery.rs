use trogon_oidc::OidcError;

use crate::support::Provider;

#[tokio::test]
async fn advertised_issuer_must_be_spelled_exactly_as_configured() {
    let provider = Provider::new().await;
    provider.discover(&provider.issuer).await.expect("exact issuer");
    let normalized_equal = format!("{}/", provider.issuer);
    assert!(matches!(
        provider.discover(&normalized_equal).await,
        Err(OidcError::IssuerMismatch)
    ));
}
