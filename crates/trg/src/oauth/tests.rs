use std::collections::HashMap;

use secrecy::SecretString;

use super::*;
use crate::oauth::store::OAuthCredentialStore;
use crate::secrets::fake::FakeBackend;
use crate::telemetry::testing::capture;

#[test]
fn a_static_authorization_header_needs_no_oauth_and_says_so_on_the_span() {
    let profile = ResolvedMcpServer {
        secrets: None,
        url: SecretString::from("https://example.com/mcp".to_string()),
        transport: None,
        max_disconnected_time: None,
        initial_retry_interval: None,
        override_protocol_version: None,
        http_headers: HashMap::from([(AUTHORIZATION, SecretString::from("Bearer token".to_string()))]),
    };
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/weather").expect("path");
    let http = OAuthHttp::traced().expect("client");

    let (outcome, trace) = capture(|| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
            .block_on(ensure_credentials_for(
                &profile,
                "weather",
                &backend,
                &path,
                None,
                Reuse::Accept,
                &http,
            ))
    });

    assert!(matches!(outcome, Ok(EnsureOutcome::NoAuthRequired)));
    assert_eq!(
        trace
            .attribute("ensure credentials", MCP_AUTH_OUTCOME)
            .map(|value| value.to_string())
            .as_deref(),
        Some("none")
    );
    assert_eq!(trace.spans.len(), 1);
}

async fn manager_over(backend: &Backend, path: &SecretPath) -> AuthorizationManager {
    let mut manager = AuthorizationManager::new("https://example.com/mcp")
        .await
        .expect("manager");
    manager.set_credential_store(OAuthCredentialStore::new(
        backend.clone(),
        path.clone(),
        "weather",
        None,
    ));
    manager
}

async fn seed_token(backend: &Backend, path: &SecretPath, received_at: u64, expires_in: u64, refresh: bool) {
    let refresh = if refresh {
        r#","refresh_token":"fake-refresh""#
    } else {
        ""
    };
    let raw = format!(
        r#"{{"client_id":"c","token_response":{{"access_token":"fake-access","token_type":"bearer","expires_in":{expires_in}{refresh}}},"granted_scopes":[],"token_received_at":{received_at}}}"#
    );
    let mut map = crate::secrets::SecretMap::new();
    map.insert(
        crate::secrets::SecretKey::parse(crate::oauth::store::CREDENTIALS_KEY).expect("key"),
        SecretString::from(raw),
    );
    backend.set(path, &map).await.expect("seed");
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs()
}

#[tokio::test]
async fn a_credential_with_a_live_access_token_is_usable() {
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/weather").expect("path");
    seed_token(&backend, &path, now(), 3600, true).await;

    let state = stored_state(&manager_over(&backend, &path).await).await.expect("state");

    assert_eq!(state, StoredState::Usable);
}

#[tokio::test]
async fn a_credential_that_is_missing_is_stale() {
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/weather").expect("path");

    let state = stored_state(&manager_over(&backend, &path).await).await.expect("state");

    assert_eq!(state, StoredState::Stale);
}

#[tokio::test]
async fn a_credential_store_failure_is_not_mistaken_for_a_stale_credential() {
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/weather").expect("path");
    let Backend::Fake(fake) = &backend else { unreachable!() };
    fake.set_get_failure(Some(crate::secrets::FakeFailure::Transport));

    let state = stored_state(&manager_over(&backend, &path).await).await;

    assert!(state.is_err(), "an unreachable backend must not discard the credential");
}

#[test]
fn an_unusable_credential_names_the_command_that_fixes_it() {
    let error = EnsureError::unusable("my server", AuthError::AuthorizationRequired);

    let message = error.to_string();

    assert!(message.contains("trg mcp auth login --server 'my server'"), "{message}");
    assert_eq!(error.error_type(), "credentials_unusable");
}

#[test]
fn reauthorized_is_its_own_outcome() {
    assert_eq!(AuthOutcome::Reauthorized.as_str(), "reauthorized");
}

async fn seed_raw(backend: &Backend, path: &SecretPath, raw: &str) {
    let mut map = crate::secrets::SecretMap::new();
    map.insert(
        crate::secrets::SecretKey::parse(crate::oauth::store::CREDENTIALS_KEY).expect("key"),
        SecretString::from(raw.to_string()),
    );
    backend.set(path, &map).await.expect("seed");
}

#[tokio::test]
async fn a_malformed_stored_credential_blocks_a_read_but_not_clearing_the_primary_path() {
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/laptop/weather").expect("path");
    let shared = SecretPath::parse("mcp/weather").expect("shared");
    seed_raw(&backend, &path, "{ not json").await;
    seed_token(&backend, &shared, now(), 3600, true).await;
    let mut manager = manager_over(&backend, &path).await;
    assert!(manager.initialize_from_store().await.is_err(), "the read must fail");

    clear_primary(&backend, &path, "weather").await.expect("clear");

    assert!(backend.get(&path).await.expect("get").is_none());
    assert!(
        backend.get(&shared).await.expect("get").is_some(),
        "shared path is kept"
    );
}

#[test]
fn a_token_that_failed_for_another_reason_does_not_blame_the_credential() {
    let error = EnsureError::for_failed_token("weather", AuthError::InternalError("network down".to_string()));

    let message = error.to_string();

    assert!(
        message.contains("could not refresh access token for `weather`"),
        "{message}"
    );
    assert!(!message.contains("trg mcp auth login"), "{message}");
    assert_eq!(error.error_type(), "token_unavailable");
}

#[test]
fn a_rejected_credential_is_still_unusable() {
    let error = EnsureError::for_failed_token("weather", AuthError::TokenExpired);

    assert_eq!(error.error_type(), "credentials_unusable");
}

#[tokio::test]
async fn a_flow_that_left_only_the_rejected_credential_behind_is_told_apart_from_a_fresh_grant() {
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/weather").expect("path");
    seed_token(&backend, &path, 0, 1, true).await;
    let rejected = primary_access_token(&backend, &path, "weather").await.expect("read");

    let unchanged = primary_access_token(&backend, &path, "weather").await.expect("read");
    assert!(same_token(rejected.as_ref(), unchanged.as_ref()));

    seed_raw(
        &backend,
        &path,
        r#"{"client_id":"c","token_response":{"access_token":"fresh-access","token_type":"bearer"},"granted_scopes":[],"token_received_at":0}"#,
    )
    .await;
    let replaced = primary_access_token(&backend, &path, "weather").await.expect("read");
    assert!(!same_token(rejected.as_ref(), replaced.as_ref()));
}

#[tokio::test]
async fn nothing_stored_is_never_mistaken_for_the_rejected_credential() {
    let backend = Backend::Fake(FakeBackend::new());
    let path = SecretPath::parse("mcp/weather").expect("path");

    let stored = primary_access_token(&backend, &path, "weather").await.expect("read");

    assert!(stored.is_none());
    assert!(!same_token(None, stored.as_ref()));
}
