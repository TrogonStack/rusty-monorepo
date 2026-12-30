//! What a signed login sends to the server, checked against a stand-in that
//! issues a nonce, records `CONNECT`, and accepts the connection.
#![allow(clippy::unwrap_used)]

use std::io::Write;
use std::time::Duration;

use base64::prelude::{Engine, BASE64_URL_SAFE_NO_PAD};
use nkeys::KeyPair;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use trogon_nats::{connect_options, ConnectError, NatsConfig, SettingError};
use trogon_std::env::InMemoryEnv;

const NONCE: &str = "a-server-nonce";
const JWT: &str = "eyJ0eXAiOiJKV1QifQ.e30.c2ln";
const WAIT: Duration = Duration::from_secs(10);

fn env_with(pairs: &[(&str, &str)]) -> InMemoryEnv {
    let mut env = InMemoryEnv::new();
    for &(name, value) in pairs {
        env.set(name, value);
    }
    env
}

async fn accepting_server() -> (String, JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let info = format!(
            r#"INFO {{"server_id":"S","version":"2.12.0","go":"go","host":"127.0.0.1","port":{port},"headers":true,"max_payload":1048576,"proto":1,"nonce":"{NONCE}"}}"#
        );
        socket.write_all(format!("{info}\r\n").as_bytes()).await.unwrap();
        let mut lines = BufReader::new(&mut socket).lines();
        let connect = loop {
            let line = lines.next_line().await.unwrap().unwrap();
            if let Some(sent) = line.strip_prefix("CONNECT ") {
                break serde_json::from_str(sent).unwrap();
            }
        };
        socket.write_all(b"PONG\r\n").await.unwrap();
        connect
    });
    (format!("nats://127.0.0.1:{port}"), served)
}

async fn sent_login(pairs: &[(&str, &str)]) -> Value {
    let (url, served) = accepting_server().await;
    let mut env = env_with(pairs);
    env.set("NATS_URL", url.as_str());
    env.set("NATS_TLS_DISABLED", "true");
    let config = NatsConfig::from_env(&env);

    let options = connect_options(&config, &env).await.unwrap();
    let _client = tokio::time::timeout(WAIT, options.connect(&config.servers))
        .await
        .unwrap()
        .unwrap();

    tokio::time::timeout(WAIT, served).await.unwrap().unwrap()
}

async fn failure(pairs: &[(&str, &str)]) -> ConnectError {
    let env = env_with(pairs);
    connect_options(&NatsConfig::from_env(&env), &env).await.unwrap_err()
}

fn file_with(contents: &str) -> (tempfile::NamedTempFile, String) {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(contents.as_bytes()).unwrap();
    let path = file.path().display().to_string();
    (file, path)
}

fn creds(jwt: &str, seed: &str) -> String {
    format!(
        "-----BEGIN NATS USER JWT-----\n{jwt}\n------END NATS USER JWT------\n\n-----BEGIN USER NKEY SEED-----\n{seed}\n------END USER NKEY SEED------\n"
    )
}

fn assert_signed_by(key_pair: &KeyPair, login: &Value) {
    let signature = BASE64_URL_SAFE_NO_PAD.decode(login["sig"].as_str().unwrap()).unwrap();
    key_pair.verify(NONCE.as_bytes(), &signature).unwrap();
}

#[tokio::test]
async fn a_creds_file_sends_its_jwt_and_signs_the_nonce() {
    let key_pair = KeyPair::new_user();
    let (_file, path) = file_with(&creds(JWT, &key_pair.seed().unwrap()));

    let login = sent_login(&[("NATS_CREDS", &path)]).await;

    assert_eq!(login["jwt"], JWT);
    assert_signed_by(&key_pair, &login);
}

#[tokio::test]
async fn an_nkey_seed_file_sends_the_public_key_and_signs_the_nonce() {
    let key_pair = KeyPair::new_user();
    let (_file, path) = file_with(&key_pair.seed().unwrap());

    let login = sent_login(&[("NATS_NKEY", &path)]).await;

    assert_eq!(login["nkey"], key_pair.public_key());
    assert_signed_by(&key_pair, &login);
}

#[tokio::test]
async fn a_jwt_with_a_seed_signs_the_nonce() {
    let key_pair = KeyPair::new_user();
    let (_file, path) = file_with(&format!("{}\n", key_pair.seed().unwrap()));
    let seed = format!("file://{path}");

    let login = sent_login(&[("NATS_JWT", JWT), ("NATS_SEED", &seed)]).await;

    assert_eq!(login["jwt"], JWT);
    assert_signed_by(&key_pair, &login);
}

#[tokio::test]
async fn a_jwt_without_a_seed_is_still_sent() {
    let login = sent_login(&[("NATS_JWT", JWT)]).await;

    assert_eq!(login["jwt"], JWT);
    assert_eq!(login["sig"], "");
}

#[tokio::test]
async fn a_token_accompanies_a_signed_identity() {
    let key_pair = KeyPair::new_user();
    let (_file, path) = file_with(&creds(JWT, &key_pair.seed().unwrap()));

    let login = sent_login(&[("NATS_CREDS", &path), ("NATS_TOKEN", "tok")]).await;

    assert_eq!(login["auth_token"], "tok");
    assert_signed_by(&key_pair, &login);
}

#[tokio::test]
async fn unusable_creds_files_fail_before_dialing() {
    let seed = KeyPair::new_user().seed().unwrap();
    let mistyped = seed.replace(&seed[10..14], "2222");
    let (_no_seed, without_seed) = file_with("-----BEGIN NATS USER JWT-----\njwt\n------END NATS USER JWT------\n");
    let (_bad_seed, with_mistyped_seed) = file_with(&creds(JWT, &mistyped));
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path().display().to_string();

    for path in [
        "/nonexistent/user.creds",
        &without_seed,
        &with_mistyped_seed,
        &directory,
    ] {
        let err = failure(&[("NATS_CREDS", path)]).await;

        assert!(matches!(err, ConnectError::InvalidCredentials(_)), "{path}: {err:?}");
        assert!(!format!("{err} {err:?}").contains(&mistyped), "{path}");
    }
}

#[tokio::test]
async fn an_unsupported_creds_scheme_names_the_variable() {
    let err = failure(&[("NATS_CREDS", "op://vault/item/creds")]).await;

    assert!(matches!(
        err,
        ConnectError::InvalidSetting {
            setting: "NATS_CREDS",
            error: SettingError::UnsupportedScheme(_)
        }
    ));
}

#[tokio::test]
async fn an_invalid_seed_names_the_variable_it_came_from() {
    let (_file, path) = file_with("SUNOTAVALIDSEED");

    for (pairs, expected) in [
        (&[("NATS_NKEY", path.as_str())][..], "NATS_NKEY"),
        (&[("NATS_JWT", JWT), ("NATS_SEED", "SUNOTAVALIDSEED")][..], "NATS_SEED"),
    ] {
        let err = failure(pairs).await;

        assert!(
            matches!(
                err,
                ConnectError::InvalidSetting { setting, error: SettingError::InvalidSeed(_) }
                    if setting == expected
            ),
            "{expected}: {err:?}"
        );
        assert!(!format!("{err} {err:?}").contains("SUNOTAVALIDSEED"), "{expected}");
    }
}
