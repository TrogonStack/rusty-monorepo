use std::net::IpAddr;

use http::{HeaderMap, HeaderName, HeaderValue};
use secrecy::ExposeSecret;
use trogon_oidc::{bearer_token, AuthConfig, JwtConfig, RequestCredential, RequestCredentialError};

const ISSUER: &str = "https://issuer.example";
const PROXY: &str = "10.1.2.3";
const OUTSIDE: &str = "192.0.2.1";

fn direct() -> AuthConfig {
    AuthConfig::direct_oidc(
        ISSUER,
        "console",
        "https://console.example/auth/callback",
        None,
        ["openid"],
    )
    .expect("direct config")
}

fn proxy(header: &str) -> AuthConfig {
    AuthConfig::trusted_proxy(ISSUER, "console", header, ["10.0.0.0/8"]).expect("proxy config")
}

fn api() -> JwtConfig {
    JwtConfig::try_new(ISSUER, ["console-api"]).expect("bearer config")
}

fn headers(values: &[(&'static str, &str)]) -> HeaderMap {
    values
        .iter()
        .map(|(name, value)| {
            let value = HeaderValue::from_str(value).expect("header value");
            (HeaderName::from_static(name), value)
        })
        .fold(HeaderMap::new(), |mut headers, (name, value)| {
            headers.append(name, value);
            headers
        })
}

fn peer(address: &str) -> Option<IpAddr> {
    Some(address.parse().expect("peer"))
}

/// Which method was selected, and the token it was selected with.
fn selected(config: &AuthConfig, headers: &HeaderMap, peer: Option<IpAddr>) -> Result<String, RequestCredentialError> {
    config
        .request_credential(headers, peer)
        .map(|credential| match credential {
            RequestCredential::Bearer { token, config } => {
                assert_eq!(config, &api(), "a bearer token comes with the bearer settings");
                format!("bearer {}", token.expose_secret())
            }
            RequestCredential::TrustedProxy { token, config } => {
                assert_eq!(
                    config.audience.as_str(),
                    "console",
                    "a proxy token comes with the proxy settings"
                );
                format!("proxy {}", token.expose_secret())
            }
            RequestCredential::BrowserSession(config) => format!("session {}", config.client_id.as_str()),
        })
}

#[test]
fn api_tokens_can_be_added_to_either_browser_sign_in() {
    let bearer = headers(&[("authorization", "Bearer api.token")]);
    let forwarded = headers(&[("x-forwarded-access-token", "person.token")]);
    let both = headers(&[
        ("authorization", "bearer  api.token"),
        ("x-forwarded-access-token", "person.token"),
    ]);

    let direct = direct().with_bearer(api()).expect("both methods");
    assert_eq!(selected(&direct, &bearer, None).as_deref(), Ok("bearer api.token"));
    assert_eq!(
        selected(&direct, &HeaderMap::new(), None).as_deref(),
        Ok("session console")
    );

    let proxy = proxy("X-Forwarded-Access-Token")
        .with_bearer(api())
        .expect("both methods");
    assert_eq!(
        selected(&proxy, &bearer, peer(OUTSIDE)).as_deref(),
        Ok("bearer api.token")
    );
    assert_eq!(
        selected(&proxy, &forwarded, peer(PROXY)).as_deref(),
        Ok("proxy person.token")
    );
    assert_eq!(selected(&proxy, &both, peer(PROXY)).as_deref(), Ok("bearer api.token"));
}

#[test]
fn an_unusable_authorization_header_never_falls_back_to_another_method() {
    let direct = direct().with_bearer(api()).expect("both methods");
    let proxy = proxy("X-Forwarded-Access-Token")
        .with_bearer(api())
        .expect("both methods");
    for value in [
        "",
        "Bearer",
        "Bearer ",
        "Bearer api.token ",
        "Bearer api token",
        "Bearer api,token",
        "Bearer ==",
        "Basic YTpi",
        "api.token",
    ] {
        let request = headers(&[("authorization", value), ("x-forwarded-access-token", "person.token")]);
        for config in [&direct, &proxy] {
            assert_eq!(
                selected(config, &request, peer(PROXY)),
                Err(RequestCredentialError::Malformed),
                "{value:?}"
            );
        }
    }
    let repeated = headers(&[("authorization", "Bearer one"), ("authorization", "Bearer two")]);
    assert_eq!(
        selected(&direct, &repeated, None),
        Err(RequestCredentialError::Malformed)
    );
    let oversized = format!("Bearer {}", "a".repeat(128 * 1024 + 1));
    assert_eq!(
        selected(&direct, &headers(&[("authorization", &oversized)]), None),
        Err(RequestCredentialError::Malformed)
    );
}

#[test]
fn a_proxy_token_counts_only_from_a_trusted_proxy() {
    for (config, name, value) in [
        (
            proxy("X-Forwarded-Access-Token"),
            "x-forwarded-access-token",
            "person.token",
        ),
        (proxy("Authorization"), "authorization", "Bearer person.token"),
    ] {
        let request = headers(&[(name, value)]);
        assert_eq!(
            selected(&config, &request, peer(PROXY)).as_deref(),
            Ok("proxy person.token")
        );
        assert_eq!(
            selected(&config, &request, peer("::ffff:10.1.2.3")).as_deref(),
            Ok("proxy person.token"),
            "a dual-stack listener reports an IPv4 proxy as a mapped address"
        );
        for untrusted in [peer(OUTSIDE), peer("::ffff:192.0.2.1"), None] {
            assert_eq!(
                selected(&config, &request, untrusted),
                Err(RequestCredentialError::UntrustedPeer)
            );
        }
        assert_eq!(
            selected(&config, &HeaderMap::new(), peer(PROXY)),
            Err(RequestCredentialError::Missing)
        );
    }
}

#[test]
fn a_method_that_is_off_is_ignored() {
    let bearer = headers(&[("authorization", "Bearer api.token")]);
    assert_eq!(selected(&direct(), &bearer, None).as_deref(), Ok("session console"));
    assert_eq!(
        selected(&proxy("X-Forwarded-Access-Token"), &bearer, peer(PROXY)),
        Err(RequestCredentialError::Missing)
    );

    let bearer_only = AuthConfig::from(api());
    let forwarded = headers(&[("x-forwarded-access-token", "person.token")]);
    assert_eq!(selected(&bearer_only, &bearer, None).as_deref(), Ok("bearer api.token"));
    assert_eq!(
        selected(&bearer_only, &forwarded, peer(PROXY)),
        Err(RequestCredentialError::Missing)
    );
}

#[test]
fn a_forwarding_application_sees_no_token_only_without_the_header() {
    assert!(matches!(bearer_token(&HeaderMap::new()), Ok(None)));
    let key = bearer_token(&headers(&[("authorization", "Bearer opaque_key-1")]))
        .expect("well-formed header")
        .expect("token");
    assert_eq!(key.expose_secret(), "opaque_key-1");
    for value in ["", "Bearer ", "Basic YTpi"] {
        assert!(matches!(
            bearer_token(&headers(&[("authorization", value)])),
            Err(RequestCredentialError::Malformed)
        ));
    }
}

#[test]
fn a_selected_token_is_not_printed() {
    let config = direct().with_bearer(api()).expect("both methods");
    let request = headers(&[("authorization", "Bearer api.token")]);
    let credential = config.request_credential(&request, None).expect("bearer");
    assert!(!format!("{credential:?}").contains("api.token"));
}
