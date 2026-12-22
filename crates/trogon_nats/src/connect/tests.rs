use super::*;
use crate::credential_value::{CredentialValue, Location, NKeySeed};
use crate::tls::ClientCertificate;
use async_nats::{ClientError, ServerError};
use std::collections::HashMap;

const REFUSING_SERVER: &str = "127.0.0.1:1";

fn env_with(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|&(k, v)| (k.to_owned(), v.to_owned())).collect()
}

fn config_with(auth: NatsAuth) -> NatsConfig {
    NatsConfig::new(vec!["nats://127.0.0.1:4222".to_string()], auth)
}

fn value(raw: &str) -> CredentialValue {
    CredentialValue::parse(raw).unwrap()
}

fn client_cert(cert: &str, key: &str) -> Option<ClientCertificate> {
    Some(ClientCertificate {
        cert: Location::parse(cert).unwrap(),
        key: Location::parse(key).unwrap(),
    })
}

async fn options_error(pairs: &[(&str, &str)]) -> ConnectError {
    let env = env_with(pairs);
    connect_options(&NatsConfig::from_env(&env), &env).await.unwrap_err()
}

#[test]
fn reconnect_delay_skips_the_wait_before_the_first_attempt() {
    assert_eq!(reconnect_delay(0), Duration::ZERO);
    assert_eq!(reconnect_delay(1), Duration::ZERO);
}

#[test]
fn reconnect_delay_backs_off_exponentially_up_to_the_cap() {
    assert_eq!(reconnect_delay(2).as_secs(), 4);
    assert_eq!(reconnect_delay(3).as_secs(), 8);
    assert_eq!(reconnect_delay(4).as_secs(), 16);
    assert_eq!(reconnect_delay(5).as_secs(), 30);
    assert_eq!(reconnect_delay(100).as_secs(), 30);
    assert_eq!(reconnect_delay(usize::MAX).as_secs(), 30);
}

#[test]
fn log_event_handles_every_variant() {
    log_event(&Event::Connected);
    log_event(&Event::Disconnected);
    log_event(&Event::ServerError(ServerError::Other("test".to_string())));
    log_event(&Event::ClientError(ClientError::Other("test".to_string())));
    log_event(&Event::SlowConsumer(42));
    log_event(&Event::LameDuckMode);
    log_event(&Event::Closed);
    log_event(&Event::Draining);
}

#[test]
fn connect_error_display_invalid_credentials() {
    let err = ConnectError::InvalidCredentials(std::io::Error::new(std::io::ErrorKind::NotFound, "file not found"));
    assert_eq!(err.to_string(), "Failed to load credentials file: file not found");
    assert!(std::error::Error::source(&err).is_some());
}

#[tokio::test]
async fn options_accept_plain_auth_methods() {
    let env = HashMap::new();
    for auth in [
        NatsAuth::None,
        NatsAuth::UserPassword {
            user: "u".into(),
            password: value("p"),
        },
        NatsAuth::Token(value("tok")),
    ] {
        connect_options(&config_with(auth), &env).await.unwrap();
    }
}

#[cfg(feature = "nkeys")]
#[tokio::test]
async fn options_accept_every_signed_auth_method() {
    let seed = nkeys::KeyPair::new_user().seed().unwrap();
    let seed_file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(seed_file.path(), format!("{seed}\n")).unwrap();
    let env = env_with(&[("JWT_SEED", &seed), ("NKEY_SEED", &seed)]);

    let methods = [
        NatsAuth::NKey(NKeySeed::parse(&format!("file://{}", seed_file.path().display())).unwrap()),
        NatsAuth::NKey(NKeySeed::parse(&seed).unwrap()),
        NatsAuth::NKey(NKeySeed::parse("env://NKEY_SEED").unwrap()),
        NatsAuth::Jwt {
            jwt: value("jwt"),
            seed: Some(value("env://JWT_SEED")),
        },
        NatsAuth::Jwt {
            jwt: value("jwt"),
            seed: None,
        },
    ];

    for auth in methods {
        connect_options(&config_with(auth), &env).await.unwrap();
    }
}

#[cfg(feature = "nkeys")]
#[tokio::test]
async fn connect_with_missing_credentials_file_returns_invalid_credentials() {
    let config = config_with(NatsAuth::Credentials(Location::Path("/nonexistent/creds.nk".into())));

    let err = connect(&config, Duration::from_millis(100)).await.unwrap_err();

    assert!(matches!(err, ConnectError::InvalidCredentials(_)));
}

#[cfg(feature = "nkeys")]
#[tokio::test]
async fn options_reject_unsupported_creds_scheme() {
    let config = config_with(NatsAuth::Credentials(Location::parse("nsc://op/acct/user").unwrap()));

    let err = connect_options(&config, &HashMap::new()).await.unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_CREDS",
            error: SettingError::UnsupportedScheme(_)
        }
    ));
}

#[cfg(feature = "nkeys")]
#[tokio::test]
async fn options_reject_missing_nkey_file() {
    let config = config_with(NatsAuth::NKey(NKeySeed::parse("/nonexistent/seed.nk").unwrap()));

    let err = connect_options(&config, &HashMap::new()).await.unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_NKEY",
            error: SettingError::SeedFileRead(_)
        }
    ));
}

#[cfg(feature = "nkeys")]
#[tokio::test]
async fn options_reject_invalid_jwt_seed() {
    let config = config_with(NatsAuth::Jwt {
        jwt: value("jwt"),
        seed: Some(value("not-a-seed")),
    });

    let err = connect_options(&config, &HashMap::new()).await.unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_SEED",
            error: SettingError::InvalidSeed(_)
        }
    ));
}

#[cfg(feature = "nkeys")]
#[tokio::test]
async fn resolve_jwt_drops_surrounding_whitespace() {
    let env = env_with(&[("USER_JWT", "eyJ0eXAi.payload.sig\n")]);

    let from_env = signed::resolve_jwt(&value("env://USER_JWT"), &env).await.unwrap();
    let literal = signed::resolve_jwt(&value("eyJ0eXAi.payload.sig\n"), &env)
        .await
        .unwrap();

    assert_eq!(from_env, "eyJ0eXAi.payload.sig");
    assert_eq!(literal, "eyJ0eXAi.payload.sig");
}

#[cfg(feature = "nkeys")]
#[tokio::test]
async fn jwt_signer_signs_the_nonce_with_the_seed() {
    let key_pair = std::sync::Arc::new(nkeys::KeyPair::new_user());
    let signer = signed::jwt_signer(std::sync::Arc::clone(&key_pair));

    let signature = signer(b"nonce".to_vec()).await.unwrap();

    key_pair.verify(b"nonce", &signature).unwrap();
}

#[cfg(not(feature = "nkeys"))]
#[tokio::test]
async fn signed_auth_fails_instead_of_connecting_unauthenticated() {
    let seed = nkeys::KeyPair::new_user().seed().unwrap();
    let cases = [
        (NatsAuth::Credentials(Location::Path("/c.creds".into())), "NATS_CREDS"),
        (NatsAuth::NKey(NKeySeed::parse(&seed).unwrap()), "NATS_NKEY"),
        (
            NatsAuth::Jwt {
                jwt: value("jwt"),
                seed: Some(value("seed")),
            },
            "NATS_JWT",
        ),
        (
            NatsAuth::Jwt {
                jwt: value("jwt"),
                seed: None,
            },
            "NATS_JWT",
        ),
    ];

    for (auth, expected) in cases {
        let config = config_with(auth);
        let options = connect_options(&config, &HashMap::new()).await.unwrap_err();
        let connecting = connect(&config, Duration::from_millis(100)).await.unwrap_err();

        for err in [options, connecting] {
            assert!(
                matches!(
                    err,
                    ConnectError::InvalidSetting { setting, error: SettingError::FeatureDisabled("nkeys") }
                        if setting == expected
                ),
                "{expected}"
            );
        }
    }
}

#[tokio::test]
async fn options_reject_unsupported_secret_scheme() {
    let config = config_with(NatsAuth::Token(value("op://vault/item/field")));

    let err = connect_options(&config, &HashMap::new()).await.unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_TOKEN",
            ..
        }
    ));
}

#[tokio::test]
async fn options_resolve_references_against_the_given_env() {
    let env = env_with(&[("TOKEN", "from-map")]);

    connect_options(&config_with(NatsAuth::Token(value("env://TOKEN"))), &env)
        .await
        .unwrap();
    let err = connect_options(&config_with(NatsAuth::Token(value("env://MISSING"))), &env)
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_TOKEN",
            error: SettingError::EnvUnset(_)
        }
    ));
}

#[tokio::test]
async fn options_apply_tls_settings() {
    let env = HashMap::new();
    let with_ca = NatsTls::Enabled {
        ca: Location::parse("/ca.pem"),
        client_cert: client_cert("/c.pem", "file:///k.pem"),
    };
    let cert_only = NatsTls::Enabled {
        ca: None,
        client_cert: client_cert("/c.pem", "/k.pem"),
    };

    for tls in [with_ca, cert_only, NatsTls::Disabled] {
        connect_options(&config_with(NatsAuth::None).with_tls(tls), &env)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn options_reject_unsupported_tls_schemes() {
    let env = HashMap::new();
    let ca = NatsTls::Enabled {
        ca: Location::parse("op://vault/ca"),
        client_cert: None,
    };
    let cert = NatsTls::Enabled {
        ca: None,
        client_cert: client_cert("op://vault/cert", "/k.pem"),
    };
    let key = NatsTls::Enabled {
        ca: None,
        client_cert: client_cert("/c.pem", "op://vault/key"),
    };

    for (tls, expected) in [(ca, "NATS_CA"), (cert, "NATS_CERT"), (key, "NATS_KEY")] {
        let err = connect_options(&config_with(NatsAuth::None).with_tls(tls), &env)
            .await
            .unwrap_err();
        assert!(
            matches!(err, ConnectError::InvalidSetting { setting, .. } if setting == expected),
            "{expected}"
        );
    }
}

#[tokio::test]
async fn options_report_tls_misconfigurations() {
    assert_eq!(
        options_error(&[("NATS_CERT", "/c.pem")]).await.to_string(),
        "Invalid NATS_CERT: must be set together with NATS_KEY"
    );
    assert_eq!(
        options_error(&[("NATS_KEY", "/k.pem"), ("NATS_CA", "/ca.pem")])
            .await
            .to_string(),
        "Invalid NATS_KEY: must be set together with NATS_CERT"
    );
    assert_eq!(
        options_error(&[("NATS_TLS_DISABLED", "false")]).await.to_string(),
        "Invalid NATS_TLS_DISABLED: `false` is not one of true, 1, yes"
    );
    assert_eq!(
        options_error(&[("NATS_TLS_DISABLED", "true"), ("NATS_CA", "/ca.pem")])
            .await
            .to_string(),
        "Invalid NATS_TLS_DISABLED: cannot be combined with NATS_CA"
    );
}

#[tokio::test]
async fn connect_reports_a_tls_misconfiguration_without_connecting() {
    let env = env_with(&[("NATS_TLS_DISABLED", "off")]);

    let err = connect(&NatsConfig::from_env(&env), Duration::from_millis(100))
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_TLS_DISABLED",
            error: SettingError::UnrecognizedValue { .. }
        }
    ));
}

#[tokio::test]
async fn connect_reports_conflicting_url_credentials() {
    let env = env_with(&[("NATS_URL", "nats://a:1@h1:4222,nats://b:2@h2:4222")]);

    let err = connect(&NatsConfig::from_env(&env), Duration::from_millis(100))
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_URL",
            error: SettingError::ConflictingUserinfo
        }
    ));
}

#[tokio::test]
async fn no_servers_is_reported() {
    let config = NatsConfig::new(Vec::new(), NatsAuth::None);

    assert!(matches!(
        connect_options(&config, &HashMap::new()).await.unwrap_err(),
        ConnectError::NoServers
    ));
    assert!(matches!(
        connect_or_fail(&config, Duration::from_millis(100)).await.unwrap_err(),
        ConnectError::NoServers
    ));
}

#[tokio::test]
async fn an_unreachable_server_fails_connect_or_fail_without_naming_it() {
    let config = NatsConfig::new(
        vec![format!("nats://user:redaction-test-secret@{REFUSING_SERVER}")],
        NatsAuth::None,
    )
    .with_tls(NatsTls::Disabled);

    let err = connect_or_fail(&config, Duration::from_secs(1)).await.unwrap_err();

    assert!(matches!(err, ConnectError::ConnectionFailed { .. }));
    let message = err.to_string();
    assert!(message.starts_with("Failed to connect to NATS: "), "{message}");
    assert!(!message.contains(REFUSING_SERVER), "{message}");
    assert!(!message.contains("redaction-test-secret"), "{message}");
}

#[tokio::test]
async fn connect_once_fails_with_the_given_auth_and_customizer_runs() {
    let config = NatsConfig::new(vec![format!("nats://{REFUSING_SERVER}")], NatsAuth::None).with_tls(NatsTls::Disabled);
    let called = std::sync::atomic::AtomicBool::new(false);

    let err = connect_once_with(&config, NatsAuth::Token(value("tok")), Duration::from_secs(1), |opts| {
        called.store(true, std::sync::atomic::Ordering::SeqCst);
        opts.name("test-client")
    })
    .await
    .unwrap_err();

    assert!(matches!(err, ConnectError::ConnectionFailed { .. }));
    assert!(
        called.load(std::sync::atomic::Ordering::SeqCst),
        "customizer was not applied"
    );
}

#[tokio::test]
async fn connect_with_applies_the_customizer_after_the_defaults() {
    let config = NatsConfig::new(vec![format!("nats://{REFUSING_SERVER}")], NatsAuth::None).with_tls(NatsTls::Disabled);
    let called = std::sync::atomic::AtomicBool::new(false);

    // Returns before any server answers, so an unreachable server still yields a client.
    let client = connect_with(&config, Duration::from_millis(200), |opts| {
        called.store(true, std::sync::atomic::Ordering::SeqCst);
        opts.name("test-client")
    })
    .await
    .unwrap();

    assert!(
        called.load(std::sync::atomic::Ordering::SeqCst),
        "customizer was not applied"
    );
    drop(client);
}

#[test]
fn redact_server_userinfo_hides_credentials() {
    assert_eq!(
        redact_server_userinfo("nats://user:pass@host:4222"),
        "nats://<redacted>@host:4222"
    );
    assert_eq!(redact_server_userinfo("token@host:4222"), "<redacted>@host:4222");
    assert_eq!(redact_server_userinfo("nats://host:4222"), "nats://host:4222");
    assert_eq!(
        redact_server_userinfo("nats://u:p@ss/w@rd@host"),
        "nats://<redacted>@host"
    );
}
