use trogon_oidc::{AuthorizationAttempt, OidcClient, OidcError, ProviderMetadata};

fn metadata() -> ProviderMetadata {
    ProviderMetadata {
        issuer: "https://issuer.example".to_owned(),
        authorization_endpoint: "https://issuer.example/authorize".to_owned(),
        token_endpoint: "https://issuer.example/token".to_owned(),
        jwks_uri: "https://issuer.example/jwks".to_owned(),
        response_types_supported: vec!["code".to_owned()],
        code_challenge_methods_supported: vec!["S256".to_owned()],
        id_token_signing_alg_values_supported: vec!["ES256".to_owned()],
        token_endpoint_auth_methods_supported: Vec::new(),
    }
}

#[test]
fn authorization_binds_state_nonce_and_pkce() {
    let client = OidcClient::from_metadata(metadata()).expect("metadata");
    let attempt = client
        .authorization("console", "https://console.example/callback", &["openid", "profile"])
        .expect("authorization");
    let query = attempt.url().query().expect("query");
    assert!(query.contains("response_type=code"));
    assert!(query.contains("code_challenge_method=S256"));
    assert!(query.contains("client_id=console"));
    assert!(!attempt.state().is_empty());
    assert!(!attempt.nonce().is_empty());
    assert!(attempt.validate_state(attempt.state()).is_ok());
    assert!(matches!(attempt.validate_state("wrong"), Err(OidcError::StateMismatch)));
    let restored: AuthorizationAttempt =
        serde_json::from_str(&serde_json::to_string(&attempt).expect("serialize attempt"))
            .expect("deserialize attempt");
    assert_eq!(restored.url(), attempt.url());
    assert_eq!(restored.state(), attempt.state());
    assert_eq!(restored.nonce(), attempt.nonce());
}

#[test]
fn attempt_debug_output_omits_the_login_bindings() {
    let client = OidcClient::from_metadata(metadata()).expect("metadata");
    let attempt = client
        .authorization("console", "https://console.example/callback", &["openid"])
        .expect("authorization");
    let output = format!("{attempt:?}");
    assert!(output.contains("https://issuer.example/authorize"));
    assert!(!output.contains(attempt.state()));
    assert!(!output.contains(attempt.nonce()));
    assert!(!output.contains("code_challenge"));
}

#[test]
fn rejects_http_issuer_and_non_loopback_redirect() {
    assert!(matches!(
        OidcClient::from_metadata(ProviderMetadata {
            issuer: "http://issuer.example".to_owned(),
            ..metadata()
        }),
        Err(OidcError::InvalidIssuer(_))
    ));
    let client = OidcClient::from_metadata(metadata()).expect("metadata");
    assert!(matches!(
        client.authorization("console", "http://console.example/callback", &["openid"]),
        Err(OidcError::InvalidRedirect(_))
    ));
}

#[test]
fn rejects_missing_openid_scope() {
    let client = OidcClient::from_metadata(metadata()).expect("metadata");
    assert!(matches!(
        client.authorization("console", "https://console.example/callback", &["profile"]),
        Err(OidcError::InvalidScopes)
    ));
}
