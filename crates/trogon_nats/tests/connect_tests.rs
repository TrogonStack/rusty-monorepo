#![allow(clippy::unwrap_used)]

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use trogon_std::env::InMemoryEnv;

use trogon_nats::{
    connect, connect_once_with, connect_options, connect_or_fail, connect_with, redact_server_userinfo,
    ClientCertificate, ConnectError, CredentialValue, Location, NatsAuth, NatsConfig, NatsIdentity, NatsTls,
    ReconnectPolicy, SettingError,
};

const REFUSING_SERVER: &str = "127.0.0.1:1";
const TEST_CERT_PEM: &str = "-----BEGIN CERTIFICATE-----\nAQID\n-----END CERTIFICATE-----\n";

fn env_with(pairs: &[(&str, &str)]) -> InMemoryEnv {
    let mut env = InMemoryEnv::new();
    for &(name, value) in pairs {
        env.set(name, value);
    }
    env
}

fn config_with(auth: impl Into<NatsAuth>) -> NatsConfig {
    NatsConfig::new(vec!["nats://127.0.0.1:4222".to_string()], auth.into())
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
    let policy = ReconnectPolicy::default();
    assert_eq!(policy.delay(0), Duration::ZERO);
    assert_eq!(policy.delay(1), Duration::ZERO);
}

#[test]
fn reconnect_delay_backs_off_exponentially_up_to_the_cap() {
    let policy = ReconnectPolicy::default();
    assert_eq!(policy.delay(2).as_secs(), 4);
    assert_eq!(policy.delay(3).as_secs(), 8);
    assert_eq!(policy.delay(4).as_secs(), 16);
    assert_eq!(policy.delay(5).as_secs(), 30);
    assert_eq!(policy.delay(100).as_secs(), 30);
    assert_eq!(policy.delay(usize::MAX).as_secs(), 30);
}

#[test]
fn reconnect_policy_accepts_setup_specific_defaults() {
    let policy = ReconnectPolicy::new(2, Duration::from_secs(10));

    assert_eq!(policy.first_attempt_without_delay(), 2);
    assert_eq!(policy.max_delay(), Duration::from_secs(10));
    assert_eq!(policy.delay(2), Duration::ZERO);
    assert_eq!(policy.delay(3), Duration::from_secs(8));
    assert_eq!(policy.delay(4), Duration::from_secs(10));
}

#[test]
fn connect_error_display_invalid_credentials() {
    let err = ConnectError::InvalidCredentials(std::io::Error::new(std::io::ErrorKind::NotFound, "file not found"));
    assert_eq!(err.to_string(), "Invalid NATS_CREDS: file not found");
    assert!(std::error::Error::source(&err).is_some());
}

#[tokio::test]
async fn options_accept_plain_auth_methods() {
    let env = InMemoryEnv::new();
    let user_password = NatsIdentity::UserPassword {
        user: "u".into(),
        password: value("p"),
    };
    for auth in [
        NatsAuth::none(),
        NatsAuth::from(user_password.clone()),
        NatsAuth::token(value("tok")),
        NatsAuth::from(user_password).with_token(value("tok")),
    ] {
        connect_options(&config_with(auth), &env).await.unwrap();
    }
}

#[tokio::test]
async fn connect_reports_an_unreadable_creds_file_instead_of_dialing() {
    let config = config_with(NatsIdentity::Credentials(Location::Path("/nonexistent/c.creds".into())));

    let err = connect(&config, Duration::from_millis(100)).await.unwrap_err();

    assert!(matches!(err, ConnectError::InvalidCredentials(_)));
}

#[tokio::test]
async fn options_reject_unsupported_secret_scheme() {
    let config = config_with(NatsAuth::token(value("op://vault/item/field")));

    let err = connect_options(&config, &InMemoryEnv::new()).await.unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_TOKEN",
            ..
        }
    ));
}

#[tokio::test]
async fn a_user_as_a_token_names_nats_user_when_it_cannot_resolve() {
    let err = options_error(&[("NATS_USER", "env://MISSING")]).await;

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_USER",
            error: SettingError::EnvUnset { .. }
        }
    ));
}

#[tokio::test]
async fn options_resolve_references_against_the_given_env() {
    let env = env_with(&[("TOKEN", "from-map")]);

    connect_options(&config_with(NatsAuth::token(value("env://TOKEN"))), &env)
        .await
        .unwrap();
    let err = connect_options(&config_with(NatsAuth::token(value("env://MISSING"))), &env)
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_TOKEN",
            error: SettingError::EnvUnset { .. }
        }
    ));
}

#[tokio::test]
async fn options_apply_tls_settings() {
    let env = InMemoryEnv::new();
    for tls in [
        NatsTls::Enabled {
            ca: None,
            client_cert: None,
        },
        NatsTls::Disabled,
    ] {
        connect_options(&config_with(NatsAuth::none()).with_tls(tls), &env)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn options_reject_invalid_tls_material_before_dialing() {
    let env = InMemoryEnv::new();
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, "pem").unwrap();
        path.display().to_string()
    };
    let (ca, cert, key) = (file("ca.pem"), file("c.pem"), file("k.pem"));
    for (tls, setting) in [
        (
            NatsTls::Enabled {
                ca: Location::parse(&ca),
                client_cert: None,
            },
            "NATS_CA",
        ),
        (
            NatsTls::Enabled {
                ca: None,
                client_cert: client_cert(&cert, &key),
            },
            "NATS_CERT",
        ),
    ] {
        let err = connect_options(&config_with(NatsAuth::none()).with_tls(tls), &env)
            .await
            .unwrap_err();
        assert!(matches!(err, ConnectError::InvalidSetting { setting: found, .. } if found == setting));
    }
}

#[tokio::test]
async fn options_reject_unsupported_tls_schemes() {
    let env = InMemoryEnv::new();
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
        let err = connect_options(&config_with(NatsAuth::none()).with_tls(tls), &env)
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
    let config = NatsConfig::new(Vec::new(), NatsAuth::none());

    assert!(matches!(
        connect_options(&config, &InMemoryEnv::new()).await.unwrap_err(),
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
        NatsAuth::none(),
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
    let config =
        NatsConfig::new(vec![format!("nats://{REFUSING_SERVER}")], NatsAuth::none()).with_tls(NatsTls::Disabled);
    let called = std::sync::atomic::AtomicBool::new(false);

    let err = connect_once_with(&config, NatsAuth::token(value("tok")), Duration::from_secs(1), |opts| {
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
    let config =
        NatsConfig::new(vec![format!("nats://{REFUSING_SERVER}")], NatsAuth::none()).with_tls(NatsTls::Disabled);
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

#[tokio::test]
async fn options_reject_unreadable_tls_files_before_dialing() {
    let dir = tempfile::tempdir().unwrap();
    let present = dir.path().join("present.pem");
    tokio::fs::write(&present, TEST_CERT_PEM).await.unwrap();
    let present = present.display().to_string();
    let missing = dir.path().join("missing.pem").display().to_string();
    let cases = [
        (
            NatsTls::Enabled {
                ca: Location::parse(&missing),
                client_cert: None,
            },
            "NATS_CA",
        ),
        (
            NatsTls::Enabled {
                ca: None,
                client_cert: client_cert(&missing, &present),
            },
            "NATS_CERT",
        ),
        (
            NatsTls::Enabled {
                ca: None,
                client_cert: client_cert(&present, &missing),
            },
            "NATS_KEY",
        ),
    ];

    for (tls, expected) in cases {
        let err = connect_options(&config_with(NatsAuth::none()).with_tls(tls), &InMemoryEnv::new())
            .await
            .unwrap_err();
        assert!(
            matches!(err, ConnectError::InvalidSetting { setting, error: SettingError::Read { .. } } if setting == expected),
            "{expected}: {err:?}"
        );
    }
}

#[tokio::test]
async fn connection_failed_redacts_server_credentials() {
    let config = NatsConfig::new(vec!["nats://user:hunter2@127.0.0.1:1".to_string()], NatsAuth::none())
        .with_tls(NatsTls::Disabled);

    let err = connect_or_fail(&config, Duration::from_millis(200)).await.unwrap_err();

    let ConnectError::ConnectionFailed { servers, .. } = &err else {
        panic!("unexpected {err:?}");
    };
    assert!(!format!("{servers:?}").contains("hunter2"));
}

#[derive(Clone, Default)]
struct RecordedEvents(Arc<Mutex<String>>);

impl<S: tracing::Subscriber> Layer<S> for RecordedEvents {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        event.record(&mut self.clone());
    }
}

impl Visit for RecordedEvents {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.lock().unwrap().push_str(&format!("{field}={value:?}\n"));
    }
}

#[tokio::test]
async fn a_malformed_address_is_reported_without_quoting_it() {
    // Without a scheme, the user name in front of the raw `://` is parsed as one.
    let config =
        NatsConfig::new(vec!["alice:s3cret://@host:4222".to_string()], NatsAuth::none()).with_tls(NatsTls::Disabled);
    let events = RecordedEvents::default();
    let guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(events.clone()));

    let err = connect_or_fail(&config, Duration::from_millis(200)).await.unwrap_err();
    drop(guard);

    let logged = events.0.lock().unwrap().clone();
    assert!(
        logged.contains("Failed to connect to NATS") && logged.contains("failed to parse server"),
        "{logged}"
    );
    for shown in [logged, format!("{err:?}")] {
        for piece in ["alice", "s3cret"] {
            assert!(!shown.contains(piece), "{piece} leaked: {shown}");
        }
    }
}
