//! Conformance cases of NATS ADR-64 (NATS Client Connection Environment
//! Variables), driven through `NatsConfig::from_env` and `connect_options`.
#![allow(clippy::unwrap_used)]

use trogon_std::env::InMemoryEnv;

use trogon_nats::{
    connect_options, ConnectError, CredentialValue, NatsAuth, NatsConfig, NatsIdentity, NatsSettings, NatsTls,
    SettingError,
};

fn env_with(pairs: &[(&str, &str)]) -> InMemoryEnv {
    let mut env = InMemoryEnv::new();
    for &(name, value) in pairs {
        env.set(name, value);
    }
    env
}

fn config(pairs: &[(&str, &str)]) -> NatsConfig {
    NatsConfig::from_env(&env_with(pairs))
}

async fn failure(pairs: &[(&str, &str)]) -> ConnectError {
    let env = env_with(pairs);
    connect_options(&NatsConfig::from_env(&env), &env).await.unwrap_err()
}

fn identity(pairs: &[(&str, &str)]) -> NatsIdentity {
    config(pairs).auth.unwrap().identity
}

#[test]
fn url_list_ignores_surrounding_whitespace_and_empty_entries() {
    let config = config(&[("NATS_URL", "  a:4222 ,, b:4222 ,  ")]);

    assert_eq!(config.servers, vec!["a:4222", "b:4222"]);
}

#[test]
fn empty_values_are_unset_for_every_variable() {
    let empty = [
        "NATS_URL",
        "NATS_USER",
        "NATS_PASSWORD",
        "NATS_TOKEN",
        "NATS_CREDS",
        "NATS_NKEY",
        "NATS_JWT",
        "NATS_SEED",
        "NATS_CERT",
        "NATS_KEY",
        "NATS_CA",
        "NATS_CONTEXT",
        "NATS_SOCKS_PROXY",
    ]
    .map(|name| (name, ""));

    let config = config(&empty);

    assert_eq!(config.servers, vec!["localhost:4222"]);
    assert!(config.auth.unwrap().is_none());
    assert_eq!(config.tls, Ok(NatsTls::default()));
    assert_eq!(config.unsupported_error, None);
}

#[test]
fn identity_precedence_follows_the_adr_order() {
    let ladder: [(&str, &str); 6] = [
        ("NATS_JWT", "jwt"),
        ("NATS_SEED", "seed"),
        ("NATS_NKEY", "/n.seed"),
        ("NATS_CREDS", "/c.creds"),
        ("NATS_USER", "u"),
        ("NATS_PASSWORD", "p"),
    ];
    let expected: [fn(&NatsIdentity) -> bool; 4] = [
        |i| matches!(i, NatsIdentity::Jwt { seed: Some(_), .. }),
        |i| matches!(i, NatsIdentity::NKey(_)),
        |i| matches!(i, NatsIdentity::Credentials(_)),
        |i| matches!(i, NatsIdentity::UserPassword { .. }),
    ];

    assert!(expected[0](&identity(&ladder[..2])));
    assert!(expected[1](&identity(&ladder[..3])));
    assert!(expected[2](&identity(&ladder[..4])));
    assert!(expected[3](&identity(&ladder)));
}

#[test]
fn a_token_is_sent_with_the_selected_identity_or_alone() {
    let with_creds = config(&[("NATS_CREDS", "/c.creds"), ("NATS_TOKEN", "tok")])
        .auth
        .unwrap();
    let alone = config(&[("NATS_TOKEN", "tok")]).auth.unwrap();

    assert!(matches!(with_creds.identity, NatsIdentity::Credentials(_)) && with_creds.token.is_some());
    assert!(matches!(alone.identity, NatsIdentity::None) && alone.token.is_some());
}

#[tokio::test]
async fn two_tokens_are_an_error_naming_the_variables_and_no_value() {
    let err = failure(&[("NATS_USER", "user-token-value"), ("NATS_TOKEN", "token-value")]).await;

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_TOKEN",
            error: SettingError::SecondToken("NATS_USER")
        }
    ));
    let message = err.to_string();
    assert!(
        message.contains("NATS_TOKEN") && message.contains("NATS_USER"),
        "{message}"
    );
    assert!(
        !message.contains("user-token-value") && !message.contains("token-value"),
        "{message}"
    );
}

#[tokio::test]
async fn a_seed_without_a_jwt_is_an_error() {
    let err = failure(&[("NATS_SEED", "seed-value")]).await;

    assert_eq!(err.to_string(), "Invalid NATS_SEED: must be set together with NATS_JWT");
}

#[tokio::test]
async fn a_malformed_selected_identity_does_not_fall_back() {
    let err = failure(&[
        ("NATS_USER", "alice"),
        ("NATS_PASSWORD", "env://MISSING"),
        ("NATS_TOKEN", "tok"),
    ])
    .await;

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_PASSWORD",
            error: SettingError::EnvUnset { .. }
        }
    ));
}

#[tokio::test]
async fn every_signed_identity_fails_explicitly() {
    for (pairs, setting) in [
        (&[("NATS_CREDS", "/c.creds")][..], "NATS_CREDS"),
        (&[("NATS_NKEY", "/n.seed")][..], "NATS_NKEY"),
        (&[("NATS_JWT", "jwt"), ("NATS_SEED", "seed")][..], "NATS_JWT"),
    ] {
        let err = failure(pairs).await;

        assert!(
            matches!(
                err,
                ConnectError::InvalidSetting { setting: found, error: SettingError::SigningUnsupported }
                    if found == setting
            ),
            "{setting}"
        );
    }
}

#[tokio::test]
async fn an_incomplete_certificate_pair_is_an_error() {
    assert_eq!(
        failure(&[("NATS_CERT", "/c.pem")]).await.to_string(),
        "Invalid NATS_CERT: must be set together with NATS_KEY"
    );
    assert_eq!(
        failure(&[("NATS_KEY", "/k.pem")]).await.to_string(),
        "Invalid NATS_KEY: must be set together with NATS_CERT"
    );
}

#[tokio::test]
async fn context_and_socks_proxy_fail_instead_of_being_ignored() {
    for name in ["NATS_CONTEXT", "NATS_SOCKS_PROXY"] {
        let err = failure(&[(name, "user:proxy-secret@proxy:1080")]).await;

        assert!(
            matches!(
                err,
                ConnectError::InvalidSetting { setting, error: SettingError::UnsupportedVariable }
                    if setting == name
            ),
            "{name}"
        );
        assert!(!err.to_string().contains("proxy-secret"), "{name}");
    }
}

#[tokio::test]
async fn errors_never_carry_secret_values() {
    let secrets = [
        "pw-secret",
        "tok-secret",
        "jwt-secret",
        "seed-secret",
        "alice-secret",
        "url-secret",
    ];
    let cases: [&[(&str, &str)]; 5] = [
        &[("NATS_USER", "alice-secret"), ("NATS_TOKEN", "tok-secret")],
        &[("NATS_SEED", "seed-secret"), ("NATS_JWT", "")],
        &[
            ("NATS_USER", "u"),
            ("NATS_PASSWORD", "pw-secret"),
            ("NATS_CERT", "/c.pem"),
        ],
        &[("NATS_JWT", "jwt-secret"), ("NATS_SEED", "seed-secret")],
        &[("NATS_URL", "nats://a:url-secret@h1:4222,nats://b:url-secret@h2:4222")],
    ];

    for pairs in cases {
        let err = failure(pairs).await;
        let shown = format!("{err} {err:?}");

        for secret in secrets {
            assert!(!shown.contains(secret), "{secret} leaked for {pairs:?}: {shown}");
        }
    }
}

#[test]
fn explicit_options_take_precedence_over_the_environment_and_url_userinfo() {
    let env = env_with(&[("NATS_USER", "env-user"), ("NATS_PASSWORD", "env-pw")]);
    let explicit = NatsSettings {
        token: Some("explicit".to_owned().into()),
        user: None,
        password: None,
        ..NatsSettings::from_env(&env)
    };

    let config = explicit.resolve(&env);
    let auth = config.auth.unwrap();

    assert!(matches!(auth.identity, NatsIdentity::None));
    assert!(matches!(auth.token.unwrap().value, CredentialValue::Literal(_)));
}

#[test]
fn explicit_auth_wins_over_url_userinfo() {
    let config = NatsConfig::new(
        vec!["nats://alice:pw@host:4222".into()],
        NatsAuth::token(CredentialValue::parse("tok").unwrap()),
    );

    assert!(matches!(config.auth.unwrap().identity, NatsIdentity::None));
    assert_eq!(config.servers, vec!["nats://host:4222"]);
}
