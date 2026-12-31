#![allow(clippy::unwrap_used)]

use trogon_std::env::InMemoryEnv;

use secrecy::ExposeSecret;
use trogon_nats::{
    AuthMisconfiguration, ClientCertificate, ConflictingUrlCredentials, CredentialValue, IncompleteClientCertificate,
    Location, NatsAuth, NatsConfig, NatsIdentity, NatsServer, NatsSettings, NatsTls, TlsMisconfiguration,
    UnsupportedVariable, ENV_NATS_CA, ENV_NATS_CERT, ENV_NATS_KEY,
};

fn literal_text(value: &CredentialValue) -> Option<&str> {
    match value {
        CredentialValue::Literal(secret) => Some(secret.expose_secret()),
        _ => None,
    }
}

fn env_with(pairs: &[(&str, &str)]) -> InMemoryEnv {
    let mut env = InMemoryEnv::new();
    for &(name, value) in pairs {
        env.set(name, value);
    }
    env
}

fn settings(pairs: &[(&str, &str)]) -> NatsSettings {
    NatsSettings::from_env(&env_with(pairs))
}

fn config(pairs: &[(&str, &str)]) -> NatsConfig {
    NatsConfig::from_env(&env_with(pairs))
}

fn tls(pairs: &[(&str, &str)]) -> Result<NatsTls, TlsMisconfiguration> {
    config(pairs).tls
}

#[test]
fn defaults_to_localhost_without_auth() {
    let config = config(&[]);

    assert_eq!(config.servers, vec!["localhost:4222"]);
    assert!(auth(&config).is_none());
}

#[test]
fn parses_comma_separated_servers() {
    let config = config(&[("NATS_URL", "host1:4222 , host2:4222 , host3:4222")]);

    assert_eq!(config.servers, vec!["host1:4222", "host2:4222", "host3:4222"]);
}

#[test]
fn empty_url_falls_back_to_default() {
    assert_eq!(config(&[("NATS_URL", "")]).servers, vec!["localhost:4222"]);
}

fn auth(config: &NatsConfig) -> &NatsAuth {
    config.auth.as_ref().unwrap()
}

fn token_text(config: &NatsConfig) -> Option<&str> {
    auth(config).token.as_ref().and_then(|token| literal_text(&token.value))
}

fn is_token_only(config: &NatsConfig) -> bool {
    matches!(auth(config).identity, NatsIdentity::None) && auth(config).token.is_some()
}

#[test]
fn creds_win_over_nkey_and_jwt() {
    let config = config(&[
        ("NATS_CREDS", "/c.creds"),
        ("NATS_NKEY", "/n.seed"),
        ("NATS_JWT", "jwt"),
    ]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::Credentials(Location::Path(ref p)) if p == std::path::Path::new("/c.creds")
    ));
}

#[test]
fn user_password_wins_over_every_other_identity() {
    let config = config(&[
        ("NATS_USER", "alice"),
        ("NATS_PASSWORD", "pw"),
        ("NATS_CREDS", "/c.creds"),
        ("NATS_NKEY", "/n.seed"),
        ("NATS_JWT", "jwt"),
        ("NATS_SEED", "seed"),
    ]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::UserPassword { ref user, ref password }
            if user == "alice" && literal_text(password) == Some("pw")
    ));
}

#[test]
fn user_alone_as_a_token_wins_over_every_other_identity() {
    let config = config(&[
        ("NATS_USER", "tok"),
        ("NATS_CREDS", "/c.creds"),
        ("NATS_NKEY", "/n.seed"),
        ("NATS_JWT", "jwt"),
    ]);

    assert!(is_token_only(&config));
    assert_eq!(token_text(&config), Some("tok"));
}

#[test]
fn creds_accept_file_scheme() {
    let config = config(&[("NATS_CREDS", "file:///c.creds")]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::Credentials(Location::Path(ref p)) if p == std::path::Path::new("/c.creds")
    ));
}

#[test]
fn nkey_wins_over_jwt() {
    let config = config(&[("NATS_NKEY", "/n.seed"), ("NATS_JWT", "jwt"), ("NATS_SEED", "seed")]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::NKey(Location::Path(ref p)) if p == std::path::Path::new("/n.seed")
    ));
}

#[test]
fn nkey_is_always_a_file_location_never_an_inline_seed() {
    let seed = "SUAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    let config = config(&[("NATS_NKEY", seed)]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::NKey(Location::Path(ref p)) if p == std::path::Path::new(seed)
    ));
}

#[test]
fn nkey_does_not_read_the_env_form() {
    let config = config(&[("NATS_NKEY", "env://NKEY_SEED")]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::NKey(Location::Unsupported(ref scheme)) if scheme == "env"
    ));
}

#[test]
fn jwt_with_seed_signs() {
    let config = config(&[("NATS_JWT", "the-jwt"), ("NATS_SEED", "the-seed")]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::Jwt { ref jwt, seed: Some(ref seed) }
            if literal_text(jwt) == Some("the-jwt") && literal_text(seed) == Some("the-seed")
    ));
}

#[test]
fn jwt_alone_is_a_bearer_jwt() {
    let config = config(&[("NATS_JWT", "the-jwt")]);

    assert!(matches!(auth(&config).identity, NatsIdentity::Jwt { seed: None, .. }));
}

#[test]
fn token_alone_is_used_by_itself() {
    let config = config(&[("NATS_TOKEN", "my-token")]);

    assert!(is_token_only(&config));
    assert_eq!(token_text(&config), Some("my-token"));
}

type Pairs<'a> = &'a [(&'a str, &'a str)];
type IdentityCheck = fn(&NatsIdentity) -> bool;

#[test]
fn token_accompanies_every_identity() {
    let cases: [(Pairs, IdentityCheck); 4] = [
        (&[("NATS_USER", "u"), ("NATS_PASSWORD", "p")], |i| {
            matches!(i, NatsIdentity::UserPassword { .. })
        }),
        (&[("NATS_CREDS", "/c.creds")], |i| {
            matches!(i, NatsIdentity::Credentials(_))
        }),
        (&[("NATS_NKEY", "/n.seed")], |i| matches!(i, NatsIdentity::NKey(_))),
        (&[("NATS_JWT", "jwt"), ("NATS_SEED", "seed")], |i| {
            matches!(i, NatsIdentity::Jwt { seed: Some(_), .. })
        }),
    ];

    for (pairs, is_identity) in cases {
        let mut pairs = pairs.to_vec();
        pairs.push(("NATS_TOKEN", "tok"));
        let config = config(&pairs);

        assert!(is_identity(&auth(&config).identity), "{pairs:?}");
        assert_eq!(token_text(&config), Some("tok"), "{pairs:?}");
    }
}

#[test]
fn token_accompanies_a_bearer_jwt() {
    let config = config(&[("NATS_JWT", "jwt"), ("NATS_TOKEN", "tok")]);

    assert!(matches!(auth(&config).identity, NatsIdentity::Jwt { seed: None, .. }));
    assert_eq!(token_text(&config), Some("tok"));
}

#[test]
fn user_alone_with_a_token_variable_is_two_tokens() {
    let config = config(&[("NATS_USER", "from-user"), ("NATS_TOKEN", "from-token")]);

    assert_eq!(config.auth.as_ref().unwrap_err(), &AuthMisconfiguration::TwoTokens);
}

#[test]
fn empty_password_makes_user_a_token() {
    let config = config(&[("NATS_USER", "tok"), ("NATS_PASSWORD", "")]);

    assert!(is_token_only(&config));
    assert_eq!(token_text(&config), Some("tok"));
    assert_eq!(auth(&config).token.as_ref().unwrap().setting, "NATS_USER");
}

#[test]
fn seed_without_jwt_is_an_error() {
    for extra in [
        &[][..],
        &[("NATS_USER", "u"), ("NATS_PASSWORD", "p")][..],
        &[("NATS_CREDS", "/c")][..],
    ] {
        let mut pairs = vec![("NATS_SEED", "the-seed")];
        pairs.extend_from_slice(extra);

        assert_eq!(
            config(&pairs).auth.as_ref().unwrap_err(),
            &AuthMisconfiguration::SeedWithoutJwt,
            "{pairs:?}"
        );
    }
}

#[test]
fn a_failed_identity_never_falls_back_to_url_userinfo() {
    let config = config(&[("NATS_SEED", "the-seed"), ("NATS_URL", "nats://alice:pw@host:4222")]);

    assert_eq!(config.auth.as_ref().unwrap_err(), &AuthMisconfiguration::SeedWithoutJwt);
    assert_eq!(config.servers, vec!["nats://host:4222"]);
}

#[test]
fn password_alone_is_ignored() {
    assert!(auth(&config(&[("NATS_PASSWORD", "pw")])).is_none());
}

#[test]
fn secret_values_may_reference_files_and_variables() {
    let config = config(&[("NATS_USER", "u"), ("NATS_PASSWORD", "env://PW")]);

    assert!(matches!(
        auth(&config).identity,
        NatsIdentity::UserPassword { password: CredentialValue::Env(ref name), .. } if name == "PW"
    ));
    let token = NatsConfig::from_env(&env_with(&[("NATS_TOKEN", "file:///run/token")]));
    assert!(matches!(
        auth(&token).token.as_ref().unwrap().value,
        CredentialValue::File(_)
    ));
}

#[test]
fn unsupported_value_scheme_is_kept_for_connect_time() {
    let config = config(&[("NATS_TOKEN", "op://vault/item/field")]);

    assert!(matches!(
        auth(&config).token.as_ref().unwrap().value,
        CredentialValue::Unsupported(ref scheme) if scheme == "op"
    ));
}

#[test]
fn context_and_socks_proxy_are_unsupported() {
    assert_eq!(
        config(&[("NATS_CONTEXT", "prod")]).unsupported_error,
        Some(UnsupportedVariable("NATS_CONTEXT"))
    );
    assert_eq!(
        config(&[("NATS_SOCKS_PROXY", "socks5://proxy:1080")]).unsupported_error,
        Some(UnsupportedVariable("NATS_SOCKS_PROXY"))
    );
    assert_eq!(
        config(&[("NATS_CONTEXT", ""), ("NATS_SOCKS_PROXY", "")]).unsupported_error,
        None
    );
}

#[test]
fn explicit_settings_win_over_the_environment_they_started_from() {
    let from_env = settings(&[("NATS_TOKEN", "env-token"), ("NATS_URL", "env-host:4222")]);
    let explicit = NatsSettings {
        token: Some("explicit-token".to_owned().into()),
        url: Some("explicit-host:4222".to_owned().into()),
        ..from_env
    };

    let config = explicit.resolve(&env_with(&[("NATS_TOKEN", "other"), ("NATS_URL", "other:4222")]));

    assert_eq!(config.servers, vec!["explicit-host:4222"]);
    assert_eq!(token_text(&config), Some("explicit-token"));
}

#[test]
fn tls_is_on_by_default() {
    assert_eq!(tls(&[]), Ok(NatsTls::default()));
}

#[test]
fn tls_needs_cert_and_key_together() {
    assert_eq!(
        tls(&[("NATS_CERT", "/c.pem")]),
        Err(TlsMisconfiguration::IncompleteClientCertificate(
            IncompleteClientCertificate::MissingKey
        ))
    );
    assert_eq!(
        tls(&[("NATS_KEY", "/k.pem")]),
        Err(TlsMisconfiguration::IncompleteClientCertificate(
            IncompleteClientCertificate::MissingCert
        ))
    );
}

#[test]
fn tls_reads_the_client_certificate() {
    assert_eq!(
        tls(&[("NATS_CERT", "/c.pem"), ("NATS_KEY", "file:///k.pem")]),
        Ok(NatsTls::Enabled {
            ca: None,
            client_cert: Some(ClientCertificate {
                cert: Location::Path("/c.pem".into()),
                key: Location::Path("/k.pem".into()),
            }),
        })
    );
}

#[test]
fn tls_ca_is_read() {
    assert_eq!(
        tls(&[("NATS_CA", "/ca.pem")]),
        Ok(NatsTls::Enabled {
            ca: Some(Location::Path("/ca.pem".into())),
            client_cert: None,
        })
    );
}

#[test]
fn tls_disabled_accepts_true_one_and_yes_in_any_case() {
    for value in ["true", "TRUE", "True", "1", "yes", "YES", "Yes"] {
        assert_eq!(tls(&[("NATS_TLS_DISABLED", value)]), Ok(NatsTls::Disabled), "{value}");
    }
}

#[test]
fn empty_tls_disabled_leaves_tls_on() {
    assert_eq!(tls(&[("NATS_TLS_DISABLED", "")]), Ok(NatsTls::default()));
}

#[test]
fn tls_disabled_rejects_every_other_value() {
    for value in ["false", "0", "no", "off", "on", "enabled", " true"] {
        assert_eq!(
            tls(&[("NATS_TLS_DISABLED", value)]),
            Err(TlsMisconfiguration::UnrecognizedDisabledValue(value.to_owned())),
            "{value}"
        );
    }
}

#[test]
fn tls_disabled_conflicts_with_every_tls_setting() {
    for setting in [ENV_NATS_CA, ENV_NATS_CERT, ENV_NATS_KEY] {
        assert_eq!(
            tls(&[("NATS_TLS_DISABLED", "true"), (setting, "/x.pem")]),
            Err(TlsMisconfiguration::DisabledAlongside(setting)),
            "{setting}"
        );
    }
}

#[test]
fn resolve_reads_tls_disabled_only_from_the_environment_it_is_given() {
    let settings = NatsSettings {
        url: Some("nats://x:4222".into()),
        ..NatsSettings::default()
    };

    assert_eq!(settings.resolve(&InMemoryEnv::new()).tls, Ok(NatsTls::default()));
    assert_eq!(
        settings.resolve(&env_with(&[("NATS_TLS_DISABLED", "yes")])).tls,
        Ok(NatsTls::Disabled)
    );
}

#[test]
fn settings_debug_redacts_secrets() {
    let debug = format!(
        "{:?}",
        settings(&[
            ("NATS_USER", "super-secret-user"),
            ("NATS_PASSWORD", "super-secret-password"),
            ("NATS_TOKEN", "super-secret-token"),
            ("NATS_CREDS", "super-secret-creds-file"),
            ("NATS_JWT", "super-secret-jwt"),
            ("NATS_SEED", "super-secret-seed"),
            ("NATS_NKEY", "super-secret-seed-file"),
            ("NATS_SOCKS_PROXY", "super-secret-proxy"),
        ])
    );

    for secret in [
        "user",
        "password",
        "token",
        "creds-file",
        "jwt",
        "seed",
        "proxy",
        "seed-file",
    ] {
        assert!(!debug.contains(&format!("super-secret-{secret}")));
    }
    assert!(debug.contains("REDACTED"));
}

fn user_password(config: &NatsConfig) -> Option<(&str, &str)> {
    match &auth(config).identity {
        NatsIdentity::UserPassword {
            user,
            password: CredentialValue::Literal(password),
        } => Some((user, password.expose_secret())),
        _ => None,
    }
}

#[test]
fn url_userinfo_becomes_user_password_and_leaves_the_address() {
    let config = config(&[(
        "NATS_URL",
        "nats://alice:s3cret@host1:4222,tls://alice:s3cret@host2:4222",
    )]);

    assert_eq!(config.servers, vec!["nats://host1:4222", "tls://host2:4222"]);
    assert_eq!(user_password(&config), Some(("alice", "s3cret")));
    assert_eq!(config.url_credentials_error, None);
}

#[test]
fn url_userinfo_without_a_password_is_a_token() {
    let config = config(&[("NATS_URL", "nats://my-token@host:4222")]);

    assert_eq!(config.servers, vec!["nats://host:4222"]);
    assert_eq!(token_text(&config), Some("my-token"));
}

#[test]
fn url_userinfo_is_percent_decoded() {
    let config = config(&[("NATS_URL", "nats://a%40b:p%40ss%3Aword%2F%25@host:4222")]);

    assert_eq!(user_password(&config), Some(("a@b", "p@ss:word/%")));
}

#[test]
fn url_token_may_hold_an_encoded_colon() {
    let config = config(&[("NATS_URL", "nats://part%3Arest@host:4222")]);

    assert_eq!(config.servers, vec!["nats://host:4222"]);
    assert_eq!(token_text(&config), Some("part:rest"));
}

#[test]
fn url_user_may_hold_an_encoded_colon() {
    let config = config(&[("NATS_URL", "nats://tenant%3Aalice:s3cret@host:4222")]);

    assert_eq!(user_password(&config), Some(("tenant:alice", "s3cret")));
}

#[test]
fn a_token_and_a_user_password_that_decode_alike_are_a_conflict() {
    let config = config(&[("NATS_URL", "nats://a%3Ab@h1:4222,nats://a:b@h2:4222")]);

    assert!(auth(&config).is_none());
    assert_eq!(config.url_credentials_error, Some(ConflictingUrlCredentials));
}

#[test]
fn url_password_may_hold_a_raw_at_sign_and_colon() {
    let config = config(&[("NATS_URL", "nats://alice:p@ss:word@host:4222")]);

    assert_eq!(config.servers, vec!["nats://host:4222"]);
    assert_eq!(user_password(&config), Some(("alice", "p@ss:word")));
}

#[test]
fn url_userinfo_is_not_read_as_a_reference() {
    let config = config(&[("NATS_URL", "nats://alice:env%3A%2F%2FPW@host:4222")]);

    assert_eq!(user_password(&config), Some(("alice", "env://PW")));
}

#[test]
fn url_userinfo_works_without_a_scheme() {
    let config = config(&[("NATS_URL", "alice:pw@host:4222")]);

    assert_eq!(config.servers, vec!["host:4222"]);
    assert_eq!(user_password(&config), Some(("alice", "pw")));
}

#[test]
fn a_padded_server_keeps_its_credentials() {
    let config = NatsConfig::new(vec![" nats://tok@host:4222\n".to_owned()], NatsAuth::none());

    assert_eq!(config.servers, vec!["nats://host:4222"]);
    assert_eq!(token_text(&config), Some("tok"));
}

#[test]
fn explicit_settings_win_over_url_userinfo() {
    let config = config(&[("NATS_URL", "nats://alice:pw@host:4222"), ("NATS_TOKEN", "tok")]);

    assert_eq!(config.servers, vec!["nats://host:4222"]);
    assert_eq!(token_text(&config), Some("tok"));
}

#[test]
fn explicit_user_password_wins_over_url_userinfo() {
    let config = config(&[
        ("NATS_URL", "nats://url-user:url-pw@host:4222"),
        ("NATS_USER", "env-user"),
        ("NATS_PASSWORD", "env-pw"),
    ]);

    assert_eq!(user_password(&config), Some(("env-user", "env-pw")));
}

#[test]
fn identical_userinfo_on_every_server_is_not_a_conflict() {
    let config = config(&[("NATS_URL", "nats://a:1@h1:4222,nats://a:1@h2:4222,h3:4222")]);

    assert_eq!(config.servers, vec!["nats://h1:4222", "nats://h2:4222", "h3:4222"]);
    assert_eq!(user_password(&config), Some(("a", "1")));
    assert_eq!(config.url_credentials_error, None);
}

#[test]
fn different_userinfo_across_servers_is_a_misconfiguration() {
    let config = config(&[("NATS_URL", "nats://a:1@h1:4222,nats://b:2@h2:4222")]);

    assert_eq!(config.servers, vec!["nats://h1:4222", "nats://h2:4222"]);
    assert!(auth(&config).is_none());
    assert_eq!(config.url_credentials_error, Some(ConflictingUrlCredentials));
}

#[test]
fn url_without_userinfo_leaves_auth_alone() {
    let config = config(&[("NATS_URL", "nats://host:4222/path@x")]);

    assert_eq!(config.servers, vec!["nats://host:4222/path@x"]);
    assert!(auth(&config).is_none());
}

#[test]
fn empty_userinfo_parts_count_as_unset() {
    assert!(auth(&config(&[("NATS_URL", "nats://@host:4222")])).is_none());
    assert!(auth(&config(&[("NATS_URL", "nats://:pw@host:4222")])).is_none());
    assert_eq!(
        token_text(&config(&[("NATS_URL", "nats://tok:@host:4222")])),
        Some("tok")
    );
}

#[test]
fn settings_debug_redacts_url_userinfo_and_user() {
    let debug = format!(
        "{:?}",
        settings(&[
            ("NATS_URL", "nats://alice:url-secret@a:4222,nats://url-token@b:4222"),
            ("NATS_USER", "user-as-token"),
        ])
    );

    for secret in ["url-secret", "url-token", "user-as-token", "alice"] {
        assert!(!debug.contains(secret), "{secret} leaked: {debug}");
    }
    assert!(debug.contains("a:4222") && debug.contains("b:4222"), "{debug}");
}

#[test]
fn config_debug_redacts_a_password_that_breaks_the_url() {
    let config = config(&[("NATS_URL", "nats://alice:url/secret@host:4222")]);

    let debug = format!("{config:?}");

    assert!(!debug.contains("secret") && !debug.contains("alice"), "{debug}");
    assert!(debug.contains("host:4222"), "{debug}");
}

#[test]
fn debug_hides_every_piece_of_a_password_split_at_a_comma() {
    for url in [
        "nats://alice:top,secret@host:4222",
        "alice:top,secret@host:4222",
        "nats://top,mid,secret@host:4222",
        "nats://alice:p@top,secret@host:4222",
    ] {
        let env = [("NATS_URL", url)];
        for debug in [format!("{:?}", settings(&env)), format!("{:?}", config(&env))] {
            for piece in ["alice", "top", "mid", "secret"] {
                assert!(!debug.contains(piece), "{piece} leaked from {url}: {debug}");
            }
            assert!(debug.contains("host:4222"), "{debug}");
        }
    }
}

#[test]
fn debug_hides_a_password_holding_a_scheme_separator() {
    let env = [("NATS_URL", "alice:s3cret://@host:4222")];

    for debug in [format!("{:?}", settings(&env)), format!("{:?}", config(&env))] {
        assert!(!debug.contains("s3cret"), "{debug}");
    }
}

#[test]
fn debug_shows_servers_without_userinfo() {
    let debug = format!(
        "{:?}",
        config(&[("NATS_URL", "nats://h1:4222,[::1]:4222,wss://h3/path")])
    );

    for server in ["nats://h1:4222", "[::1]:4222", "wss://h3/path"] {
        assert!(debug.contains(server), "{debug}");
    }
}

#[test]
fn server_debug_hides_credentials_when_printed_alone() {
    let config = config(&[("NATS_URL", "nats://alice:top,secret@host:4222")]);
    let debug = format!("{:?}", config.servers);
    for piece in ["alice", "top", "secret@"] {
        assert!(!debug.contains(piece), "{piece} leaked: {debug}");
    }

    let server = NatsServer::from("nats://alice:s3cret@host:4222");
    let debug = format!("{server:?}");
    assert!(!debug.contains("s3cret"), "{debug}");
    assert!(debug.contains("nats://<redacted>@host:4222"), "{debug}");
    assert_eq!(server.as_ref(), "nats://alice:s3cret@host:4222");
}
