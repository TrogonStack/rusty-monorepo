use reqwest::Url;
use trogon_oidc::{
    AuthConfig, AuthConfigError, AuthMode, ClientId, DirectOidcConfig, Issuer, RedirectUri, ScopeSet, TokenHeader,
};

#[test]
fn authentication_modes_construct_with_validated_value_objects() {
    let direct = AuthConfig::direct_oidc(
        "https://issuer.example",
        "console",
        "https://console.example/auth/callback",
        None,
        ["openid", "profile"],
    )
    .expect("direct config");
    assert_eq!(direct.mode(), AuthMode::DirectOidc);
    assert_eq!(
        direct.as_direct_oidc().expect("direct mode").client_id().as_str(),
        "console"
    );

    let proxy = AuthConfig::trusted_proxy(
        "https://issuer.example",
        "console",
        "X-Forwarded-Access-Token",
        ["10.0.0.0/8"],
    )
    .expect("proxy config");
    assert_eq!(proxy.mode(), AuthMode::TrustedProxy);
    assert!(proxy.trusts_proxy_peer("10.1.2.3".parse().expect("peer")));
    assert!(!proxy.trusts_proxy_peer("192.0.2.1".parse().expect("peer")));

    let jwt = AuthConfig::jwt_only("https://issuer.example", ["api"]).expect("JWT config");
    assert_eq!(jwt.mode(), AuthMode::JwtOnly);

    let restored: AuthConfig =
        serde_json::from_value(serde_json::to_value(&proxy).expect("serialize config")).expect("deserialize config");
    assert_eq!(restored, proxy);
}

#[test]
fn authentication_modes_reject_invalid_values_at_construction_and_deserialization() {
    assert!(matches!(
        AuthConfig::trusted_proxy("https://issuer.example", "console", "X-User", ["10.0.0.0/8"]),
        Err(AuthConfigError::InvalidTokenHeader)
    ));
    assert!(matches!(
        AuthConfig::trusted_proxy("https://issuer.example", "console", "Authorization", ["proxy"]),
        Err(AuthConfigError::InvalidTrustedProxyNetwork(_))
    ));
    assert!(matches!(
        AuthConfig::trusted_proxy(
            "https://issuer.example",
            "console",
            "Authorization",
            std::iter::empty::<&str>()
        ),
        Err(AuthConfigError::EmptyTrustedProxyNetworks)
    ));
    assert!(matches!(
        AuthConfig::jwt_only("https://issuer.example", std::iter::empty::<&str>()),
        Err(AuthConfigError::InvalidAudience)
    ));
    assert!(serde_json::from_str::<AuthConfig>(
        r#"{"mode":"trusted_proxy","issuer":"https://issuer.example","audience":"console","token_header":"X-User","trusted_proxy_networks":["10.0.0.0/8"]}"#
    )
    .is_err());
}

#[test]
fn authentication_config_deserialization_preserves_defaults() {
    let direct: AuthConfig = serde_json::from_str(
        r#"{"mode":"direct_oidc","issuer":"https://issuer.example","client_id":"console","redirect_uri":"https://console.example/auth/callback"}"#,
    )
    .expect("direct config");
    assert_eq!(
        direct.as_direct_oidc().expect("direct mode").scopes().as_slice(),
        ["openid"]
    );

    let proxy: AuthConfig = serde_json::from_str(
        r#"{"mode":"trusted_proxy","issuer":"https://issuer.example","audience":"console","trusted_proxy_networks":["10.0.0.0/8"]}"#,
    )
    .expect("proxy config");
    assert_eq!(proxy.token_header(), Some("X-Forwarded-Access-Token"));
}

#[test]
fn value_objects_support_standard_conversion_traits() {
    let issuer = Issuer::try_from("https://issuer.example").expect("issuer");
    let issuer_url: Url = issuer.clone().into();
    assert_eq!(&issuer_url, issuer.as_url());
    assert_eq!("https://issuer.example".parse::<Issuer>().expect("issuer"), issuer);

    let client_id = ClientId::try_from("console").expect("client ID");
    let client_id_string: String = client_id.clone().into();
    assert_eq!(client_id_string, client_id.as_str());

    let token_header = "Authorization".parse::<TokenHeader>().expect("token header");
    assert_eq!(token_header.as_str(), "Authorization");

    let scopes: ScopeSet = vec!["openid".to_owned(), "profile".to_owned()]
        .try_into()
        .expect("scopes");
    assert_eq!(scopes.as_slice(), ["openid", "profile"]);

    let config: AuthConfig = DirectOidcConfig::try_new(
        issuer,
        client_id,
        "https://console.example/auth/callback",
        None,
        scopes.as_slice(),
    )
    .expect("direct config")
    .into();
    assert_eq!(config.mode(), AuthMode::DirectOidc);
}

#[test]
fn issuer_and_redirect_uri_keep_the_registered_spelling() {
    let issuer = Issuer::try_new("https://issuer.example").expect("issuer");
    assert_eq!(issuer.as_str(), "https://issuer.example");

    let redirect_uri = RedirectUri::try_new("https://console.example:443/callback").expect("redirect URI");
    assert_eq!(redirect_uri.as_str(), "https://console.example:443/callback");
    assert_eq!(
        serde_json::to_string(&redirect_uri).expect("serialize redirect URI"),
        r#""https://console.example:443/callback""#
    );
}

#[test]
fn urls_reject_whitespace_that_parsing_would_drop() {
    for value in [
        " https://issuer.example",
        "https://issuer.example\n",
        "https://iss\tuer.example",
    ] {
        assert!(matches!(Issuer::try_new(value), Err(AuthConfigError::InvalidIssuer(_))));
        assert!(matches!(
            RedirectUri::try_new(value),
            Err(AuthConfigError::InvalidRedirectUri(_))
        ));
    }
}

#[test]
fn redirect_uri_allows_plain_http_only_on_loopback() {
    for value in [
        "http://[::1]:8080/callback",
        "http://127.0.0.1:8080/callback",
        "http://localhost/callback",
    ] {
        assert!(RedirectUri::try_new(value).is_ok(), "{value}");
    }
    assert!(RedirectUri::try_new("http://console.example/callback").is_err());
}
