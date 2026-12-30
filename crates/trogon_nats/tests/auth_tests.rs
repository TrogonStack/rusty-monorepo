#![allow(clippy::unwrap_used)]

use secrecy::ExposeSecret;
use std::path::PathBuf;
use trogon_std::env::InMemoryEnv;

use trogon_nats::{CredentialValue, Location, NatsAuth, NatsConfig, NatsIdentity, NatsTls, NatsUrl};

fn server(raw: &str) -> NatsUrl {
    raw.parse().unwrap()
}

fn env_with(pairs: &[(&str, &str)]) -> InMemoryEnv {
    let mut env = InMemoryEnv::new();
    for &(name, value) in pairs {
        env.set(name, value);
    }
    env
}

fn value(raw: &str) -> CredentialValue {
    CredentialValue::parse(raw).unwrap()
}

#[test]
fn from_env_delegates_to_settings() {
    let env = env_with(&[
        ("NATS_URL", "a:4222,b:4222"),
        ("NATS_CREDS", "/path/to/creds"),
        ("NATS_TOKEN", "tok"),
    ]);

    let config = NatsConfig::from_env(&env);
    let auth = config.auth.unwrap();

    assert_eq!(config.servers, vec!["a:4222", "b:4222"]);
    assert!(matches!(auth.identity, NatsIdentity::Credentials(_)));
    assert!(auth.token.is_some());
}

#[test]
fn from_url_convenience() {
    let config = NatsConfig::from_url(server("nats://custom:4222"));

    assert_eq!(config.servers, vec!["nats://custom:4222"]);
    assert!(config.auth.unwrap().is_none());
    assert_eq!(config.tls, Ok(NatsTls::default()));
}

#[test]
fn with_tls_attaches_tls() {
    let tls = NatsTls::Enabled {
        ca: Location::parse("/ca.pem"),
        client_cert: None,
    };

    assert_eq!(
        NatsConfig::from_url(server("nats://x:4222")).with_tls(tls.clone()).tls,
        Ok(tls)
    );
    assert_eq!(
        NatsConfig::from_url(server("nats://x:4222"))
            .with_tls(NatsTls::Disabled)
            .tls,
        Ok(NatsTls::Disabled)
    );
}

#[test]
fn description_matches_variant() {
    let described = |identity: NatsIdentity| NatsAuth::from(identity).description();

    assert_eq!(
        described(NatsIdentity::Credentials(Location::Path("/a".into()))),
        "credentials file"
    );
    assert_eq!(described(NatsIdentity::NKey(Location::Path("/k".into()))), "NKey");
    assert_eq!(NatsAuth::token(value("t")).description(), "token");
    assert_eq!(
        described(NatsIdentity::UserPassword {
            user: "u".into(),
            password: value("p")
        }),
        "user/password"
    );
    assert_eq!(
        described(NatsIdentity::Jwt {
            jwt: value("j"),
            seed: Some(value("s"))
        }),
        "JWT"
    );
    assert_eq!(
        described(NatsIdentity::Jwt {
            jwt: value("j"),
            seed: None
        }),
        "JWT without signature"
    );
    assert_eq!(NatsAuth::none().description(), "none");
}

#[test]
fn description_names_a_token_next_to_an_identity() {
    let auth = NatsAuth::from(NatsIdentity::UserPassword {
        user: "u".into(),
        password: value("p"),
    })
    .with_token(value("t"));

    assert_eq!(auth.description(), "user/password and token");
}

#[test]
fn config_describes_a_failed_auth_without_naming_a_value() {
    let config = NatsConfig::from_env(&env_with(&[("NATS_SEED", "the-seed")]));

    assert_eq!(config.auth_description(), "invalid");
}

#[test]
fn debug_redacts_secrets() {
    let user_password = format!(
        "{:?}",
        NatsAuth::from(NatsIdentity::UserPassword {
            user: "alice".into(),
            password: value("super-secret-password"),
        })
    );
    assert!(user_password.contains("alice"));
    assert!(!user_password.contains("super-secret-password"));
    assert!(user_password.contains("<redacted>"));

    let jwt = format!(
        "{:?}",
        NatsAuth::from(NatsIdentity::Jwt {
            jwt: value("super-secret-jwt"),
            seed: Some(value("super-secret-seed")),
        })
    );
    assert!(!jwt.contains("super-secret-jwt"));
    assert!(!jwt.contains("super-secret-seed"));

    let token = format!("{:?}", NatsAuth::token(value("super-secret-token")));
    assert!(!token.contains("super-secret-token"));
}

#[test]
fn debug_shows_non_secret_variants() {
    let creds = format!(
        "{:?}",
        NatsIdentity::Credentials(Location::Path(PathBuf::from("/etc/nats/app.creds")))
    );
    assert!(creds.contains("/etc/nats/app.creds"));
    let nkey = format!(
        "{:?}",
        NatsIdentity::NKey(Location::Path(PathBuf::from("super-secret.seed")))
    );
    assert!(!nkey.contains("super-secret.seed"));
    assert_eq!(format!("{:?}", NatsIdentity::None), "None");
}

#[test]
fn explicit_auth_wins_over_url_userinfo() {
    let config = NatsConfig::new(vec!["nats://alice:pw@host:4222".into()], NatsAuth::token(value("tok")));

    assert_eq!(config.servers, vec!["nats://host:4222"]);
    assert!(config.auth.unwrap().token.is_some());
    assert_eq!(config.url_credentials_error, None);
}

#[test]
fn explicit_auth_ignores_conflicting_url_userinfo() {
    let config = NatsConfig::new(
        vec!["nats://a:1@h1:4222".into(), "nats://b:2@h2:4222".into()],
        NatsAuth::token(value("tok")),
    );

    assert_eq!(config.url_credentials_error, None);
}

#[test]
fn from_url_uses_userinfo() {
    let config = NatsConfig::from_url(server("nats://alice:pw@host:4222"));

    assert_eq!(config.servers, vec!["nats://host:4222"]);
    let identity = config.auth.unwrap().identity;
    assert!(matches!(&identity, NatsIdentity::UserPassword { user, .. } if user == "alice"));
    assert!(matches!(
        &identity,
        NatsIdentity::UserPassword { password: CredentialValue::Literal(password), .. }
            if password.expose_secret() == "pw"
    ));
}
