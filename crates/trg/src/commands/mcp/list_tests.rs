use secrecy::SecretString;
use serde_json::json;

use super::*;
use crate::oauth::store::CREDENTIALS_KEY;
use crate::secrets::fake::FakeBackend;
use crate::secrets::{FakeFailure, SecretKey, SecretMap, SecretPath};

const NOW: u64 = 1_000_000;

fn credentials(received_at: Option<u64>, expires_in: Option<u64>, refresh_token: bool) -> StoredCredentials {
    let lifetime = expires_in.map_or(String::new(), |secs| format!(r#","expires_in":{secs}"#));
    let refresh = if refresh_token {
        r#","refresh_token":"super-secret-refresh""#
    } else {
        ""
    };
    let received = received_at.map_or(String::new(), |at| format!(r#","token_received_at":{at}"#));
    serde_json::from_str(&format!(
        r#"{{"client_id":"c","token_response":{{"access_token":"super-secret-access","token_type":"bearer"{lifetime}{refresh}}},"granted_scopes":[]{received}}}"#
    ))
    .expect("decode")
}

#[test]
fn nothing_stored_is_logged_out() {
    assert_eq!(classify(None, NOW), AuthState::LoggedOut);
}

#[test]
fn a_credential_without_a_token_is_logged_out() {
    let stored = StoredCredentials::new("c".to_string(), None, vec![], None);

    assert_eq!(classify(Some(&stored), NOW), AuthState::LoggedOut);
}

#[test]
fn a_token_inside_its_lifetime_is_valid_for_the_time_left() {
    let stored = credentials(Some(NOW - 600), Some(3600), true);

    assert_eq!(
        classify(Some(&stored), NOW),
        AuthState::Valid { expires_in: Some(3000) }
    );
    assert_eq!(classify(Some(&stored), NOW).describe(), "valid (expires in 50m)",);
}

#[test]
fn a_token_past_its_lifetime_is_expired_and_says_whether_it_can_be_refreshed() {
    let with = credentials(Some(NOW - 7200), Some(3600), true);
    let without = credentials(Some(NOW - 7200), Some(3600), false);

    assert_eq!(classify(Some(&with), NOW), AuthState::Expired { refresh_token: true });
    assert_eq!(
        classify(Some(&without), NOW),
        AuthState::Expired { refresh_token: false }
    );
    assert_eq!(classify(Some(&with), NOW).describe(), "expired (refresh token present)");
    assert_eq!(classify(Some(&without), NOW).describe(), "expired");
}

#[test]
fn a_token_with_no_advertised_lifetime_is_valid_without_a_countdown() {
    let stored = credentials(Some(NOW), None, false);

    assert_eq!(classify(Some(&stored), NOW), AuthState::Valid { expires_in: None });
    assert_eq!(classify(Some(&stored), NOW).describe(), "valid");
}

async fn seeded(client: &StoredCredentials) -> (Backend, FakeBackend) {
    let fake = FakeBackend::new();
    let backend = Backend::Fake(fake.clone());
    let mut map = SecretMap::new();
    map.insert(
        SecretKey::parse(CREDENTIALS_KEY).expect("key"),
        SecretString::from(serde_json::to_string(client).expect("encode")),
    );
    let path = SecretPath::parse("weather").expect("path");
    backend.set(&path, &map).await.expect("seed");
    (backend, fake)
}

#[tokio::test]
async fn a_stored_credential_is_read_from_the_backend_without_being_printed() {
    let (backend, _) = seeded(&credentials(Some(NOW - 7200), Some(3600), true)).await;

    let state = stored_state(backend, "weather", NOW).await;

    assert_eq!(state, AuthState::Expired { refresh_token: true });
    let rows = [Row {
        name: "weather".to_string(),
        url: Some("https://example.com/mcp".to_string()),
        state,
    }];
    let rendered = format!(
        "{}{}",
        table(&rows),
        serde_json::to_string(&document(&rows)).expect("json")
    );
    assert!(!rendered.contains("super-secret"), "{rendered}");
}

#[tokio::test]
async fn an_unreadable_backend_is_an_error_state_rather_than_a_failure() {
    let (backend, fake) = seeded(&credentials(Some(NOW), Some(3600), true)).await;
    fake.set_get_failure(Some(FakeFailure::Transport));

    let state = stored_state(backend, "weather", NOW).await;

    assert!(matches!(state, AuthState::Unreadable(_)), "{state:?}");
}

#[tokio::test]
async fn an_empty_backend_is_logged_out() {
    let backend = Backend::Fake(FakeBackend::new());

    assert_eq!(stored_state(backend, "weather", NOW).await, AuthState::LoggedOut);
}

fn row(name: &str, url: Option<&str>, state: AuthState) -> Row {
    Row {
        name: name.to_string(),
        url: url.map(str::to_string),
        state,
    }
}

#[test]
fn the_table_aligns_its_columns_and_keeps_going_past_a_row_that_errored() {
    let rows = [
        row(
            "observability",
            Some("https://mcp.example.com/api"),
            AuthState::LoggedOut,
        ),
        row("x", None, AuthState::Unreadable("backend unreachable".to_string())),
        row("static", Some("https://s.example.com/"), AuthState::NoAuth),
    ];

    let table = table(&rows);

    assert_eq!(
        table,
        "\
NAME           URL                          AUTH
observability  https://mcp.example.com/api  logged out
x              <unresolved>                 error: backend unreachable
static         https://s.example.com/       no auth"
    );
}

#[test]
fn the_json_document_carries_the_state_of_each_server() {
    let rows = [
        row(
            "a",
            Some("https://a.example.com/"),
            AuthState::Valid { expires_in: Some(90) },
        ),
        row(
            "b",
            Some("https://b.example.com/"),
            AuthState::Expired { refresh_token: true },
        ),
        row("c", None, AuthState::Unreadable("boom".to_string())),
        row("d", Some("https://d.example.com/"), AuthState::NoAuth),
        row("e", Some("https://e.example.com/"), AuthState::LoggedOut),
    ];

    let value = serde_json::to_value(document(&rows)).expect("json");

    assert_eq!(
        value,
        json!({ "servers": [
            { "name": "a", "url": "https://a.example.com/", "auth": "valid", "expires_in_seconds": 90 },
            { "name": "b", "url": "https://b.example.com/", "auth": "expired", "refresh_token_present": true },
            { "name": "c", "auth": "error", "error": "boom" },
            { "name": "d", "url": "https://d.example.com/", "auth": "no_auth" },
            { "name": "e", "url": "https://e.example.com/", "auth": "logged_out" },
        ] })
    );
}
