use reqwest::Url;
use trogon_oidc::{
    AuthConfig, AuthConfigError, BrowserAuth, ClaimPolicy, ClaimType, ClientId, DirectOidcConfig, Issuer, JwtConfig,
    RedirectUri, ScopeSet, TokenHeader, WellKnownClaim,
};

#[test]
fn claim_policy_accepts_typed_and_configured_rules() {
    let groups = ClaimPolicy::require(WellKnownClaim::Groups, "operators").expect("group policy");
    assert_eq!(groups, "groups=operators".parse().expect("configured policy"));
    assert!(!groups.requires_verified_email());
    let both = groups.require_verified_email();
    assert!(both.requires_verified_email());
    assert_ne!(both, ClaimPolicy::default().require_verified_email());

    let name = ClaimType::try_new("https://id.example/groups").expect("custom claim");
    let custom = ClaimPolicy::require(name, "team A=B").expect("custom policy");
    assert_eq!(
        custom,
        "https://id.example/groups=team A=B".parse().expect("configured policy")
    );
}

#[test]
fn invalid_claim_rules_never_fall_back_to_the_default_policy() {
    for input in [
        "",
        "groups",
        "=operators",
        "groups=",
        "bad name=operators",
        "groups= operators",
    ] {
        assert!(input.parse::<ClaimPolicy>().is_err(), "{input:?}");
    }
    assert!(ClaimPolicy::require(WellKnownClaim::Groups, "operators ").is_err());
}

#[test]
fn each_sign_in_method_constructs_with_validated_value_objects() {
    let direct = AuthConfig::direct_oidc(
        "https://issuer.example",
        "console",
        "https://console.example/auth/callback",
        None,
        ["openid", "profile"],
    )
    .expect("direct config");
    assert!(matches!(direct.browser(), Some(BrowserAuth::DirectOidc(_))));
    assert!(direct.bearer().is_none());
    assert_eq!(
        direct.as_direct_oidc().expect("direct mode").client_id.as_str(),
        "console"
    );

    let proxy = AuthConfig::trusted_proxy(
        "https://issuer.example",
        "console",
        "X-Forwarded-Access-Token",
        ["10.0.0.0/8"],
    )
    .expect("proxy config");
    assert!(matches!(proxy.browser(), Some(BrowserAuth::TrustedProxy(_))));
    assert!(proxy.trusts_proxy_peer("10.1.2.3".parse().expect("peer")));
    assert!(!proxy.trusts_proxy_peer("192.0.2.1".parse().expect("peer")));

    let jwt = AuthConfig::jwt_only("https://issuer.example", ["api"]).expect("JWT config");
    assert!(jwt.browser().is_none());
    assert_eq!(jwt.bearer().expect("bearer").audiences.as_slice()[0].as_str(), "api");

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
        r#"{"browser":{"mode":"trusted_proxy","issuer":"https://issuer.example","audience":"console","token_header":"X-User","trusted_proxy_networks":["10.0.0.0/8"]}}"#
    )
    .is_err());
}

#[test]
fn authentication_config_deserialization_preserves_defaults() {
    let direct: AuthConfig = serde_json::from_str(
        r#"{"browser":{"mode":"direct_oidc","issuer":"https://issuer.example","client_id":"console","redirect_uri":"https://console.example/auth/callback"}}"#,
    )
    .expect("direct config");
    assert_eq!(
        direct.as_direct_oidc().expect("direct mode").scopes.as_slice(),
        ["openid"]
    );

    let proxy: AuthConfig = serde_json::from_str(
        r#"{"browser":{"mode":"trusted_proxy","issuer":"https://issuer.example","audience":"console","trusted_proxy_networks":["10.0.0.0/8"]}}"#,
    )
    .expect("proxy config");
    assert_eq!(proxy.proxy_token_header(), Some("X-Forwarded-Access-Token"));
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
    assert!(config.as_direct_oidc().is_some());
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

#[test]
fn browser_sign_in_and_bearer_tokens_can_be_combined() {
    let config: AuthConfig = serde_json::from_str(
        r#"{
            "browser": {
                "mode": "direct_oidc",
                "issuer": "https://issuer.example",
                "client_id": "console",
                "redirect_uri": "https://console.example/auth/callback"
            },
            "bearer": {"issuer": "https://machines.example", "audiences": ["console-api"]}
        }"#,
    )
    .expect("combined config");
    assert_eq!(
        config.as_direct_oidc().expect("browser").issuer.as_str(),
        "https://issuer.example"
    );
    assert_eq!(
        config.bearer().expect("bearer").issuer.as_str(),
        "https://machines.example"
    );

    let restored: AuthConfig =
        serde_json::from_value(serde_json::to_value(&config).expect("serialize config")).expect("deserialize config");
    assert_eq!(restored, config);
}

#[test]
fn proxy_and_api_clients_cannot_share_a_token_header() {
    let bearer = || JwtConfig::try_new("https://issuer.example", ["console-api"]).expect("bearer config");
    let proxy = |header: &str| {
        AuthConfig::trusted_proxy("https://issuer.example", "console", header, ["10.0.0.0/8"]).expect("proxy config")
    };
    assert_eq!(
        proxy("Authorization").with_bearer(bearer()),
        Err(AuthConfigError::AmbiguousTokenHeader)
    );
    let combined = proxy("X-Forwarded-Access-Token")
        .with_bearer(bearer())
        .expect("combined config");
    assert!(combined.as_trusted_proxy().is_some());
    assert!(combined.bearer().is_some());
}

#[test]
fn configuration_without_a_known_sign_in_method_is_rejected() {
    assert_eq!(
        AuthConfig::try_new(None, None),
        Err(AuthConfigError::MissingAuthentication)
    );
    for config in [
        "{}",
        r#"{"mode":"jwt_only","issuer":"https://issuer.example","audiences":["api"]}"#,
        r#"{"bearer":{"issuer":"https://issuer.example","audiences":["api"]},"browsr":{}}"#,
        r#"{"bearer":{"issuer":"https://issuer.example","audiences":["api"],"audience":"x"}}"#,
        r#"{"browser":{"mode":"direct_oidc","issuer":"https://issuer.example","client_id":"console","redirect_uri":"https://console.example/callback","client_secret":"x"}}"#,
    ] {
        assert!(serde_json::from_str::<AuthConfig>(config).is_err(), "{config}");
    }
}
