use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
use trogon_oidc::{AuthorizationAttempt, ClientAuthentication, ClientId, ClientSecret, OidcError};

use crate::support::{attempt, Provider, Request};

const TOKEN_PATH: &str = "/token";

fn secret() -> ClientSecret {
    ClientSecret::try_new("s3cret:/+ value").expect("client secret")
}

async fn exchange(authentication: ClientAuthentication) -> Request {
    let provider = Provider::new().await;
    provider.reply(
        TOKEN_PATH,
        200,
        &json!({"access_token": "access", "token_type": "Bearer"}),
    );
    let client = provider.client().await;
    let attempt = attempt(&client);
    client
        .exchange_code(&attempt, attempt.state(), "code", &authentication)
        .await
        .expect("exchange code");
    provider.requests(TOKEN_PATH).remove(0)
}

#[tokio::test]
async fn public_client_sends_only_its_client_id() {
    let request = exchange(ClientAuthentication::Public).await;
    assert_eq!(request.authorization, None);
    assert!(request.body.contains("client_id=console"));
    assert!(!request.body.contains("client_secret"));
}

#[tokio::test]
async fn optional_secret_defaults_to_form_encoded_basic_authentication() {
    let request = exchange(ClientAuthentication::from(Some(secret()))).await;
    let expected = STANDARD.encode("console:s3cret%3A%2F%2B+value");
    assert_eq!(request.authorization, Some(format!("Basic {expected}")));
    assert!(!request.body.contains("client_id"));
    assert!(!request.body.contains("client_secret"));
}

#[tokio::test]
async fn secret_is_sent_in_the_body_only_when_post_is_selected() {
    let request = exchange(ClientAuthentication::ClientSecretPost(secret())).await;
    assert_eq!(request.authorization, None);
    assert!(request.body.contains("client_id=console"));
    assert!(request.body.contains("client_secret=s3cret%3A%2F%2B+value"));
}

#[test]
fn client_secret_is_not_empty_and_is_redacted() {
    assert!(matches!(ClientSecret::try_new(""), Err(OidcError::InvalidClientSecret)));
    let authentication = ClientAuthentication::ClientSecretBasic(secret());
    assert!(!format!("{authentication:?}").contains("s3cret"));
}

#[tokio::test]
async fn provider_tokens_are_redacted_from_debug_output() {
    let provider = Provider::new().await;
    provider.reply(
        TOKEN_PATH,
        200,
        &json!({
            "access_token": "hidden-access", "token_type": "Bearer",
            "refresh_token": "hidden-refresh", "id_token": "hidden-id"
        }),
    );
    let client = provider.client().await;
    let attempt = attempt(&client);
    let tokens = client
        .exchange_code(&attempt, attempt.state(), "code", &ClientAuthentication::Public)
        .await
        .expect("exchange code");
    assert_eq!(tokens.access_token.expose_secret(), "hidden-access");
    assert!(!format!("{tokens:?}").contains("hidden"));
}

#[tokio::test]
async fn stored_attempt_keeps_the_verifier() {
    let provider = Provider::new().await;
    provider.reply(
        TOKEN_PATH,
        200,
        &json!({"access_token": "access", "token_type": "Bearer"}),
    );
    let client = provider.client().await;
    let original = attempt(&client);
    let stored = serde_json::to_string(&original).expect("store attempt");
    let restored: AuthorizationAttempt = serde_json::from_str(&stored).expect("restore attempt");
    for pending in [&original, &restored] {
        client
            .exchange_code(pending, pending.state(), "code", &ClientAuthentication::Public)
            .await
            .expect("exchange code");
    }
    let requests = provider.requests(TOKEN_PATH);
    assert!(requests[0].body.contains("code_verifier="));
    assert_eq!(requests[0].body, requests[1].body);
}

#[tokio::test]
async fn token_response_requires_access_token_and_token_type() {
    let provider = Provider::new().await;
    let client = provider.client().await;
    let attempt = attempt(&client);
    for body in [
        json!({}),
        json!({"access_token": "access"}),
        json!({"token_type": "Bearer"}),
    ] {
        provider.reply(TOKEN_PATH, 200, &body);
        let result = client
            .exchange_code(&attempt, attempt.state(), "code", &ClientAuthentication::Public)
            .await;
        assert!(matches!(result, Err(OidcError::TokenResponse(_))), "{body}");
    }
}

#[tokio::test]
async fn attempt_from_another_provider_is_rejected_before_credentials_are_sent() {
    let original = Provider::new().await;
    let replacement = Provider::new().await;
    let attempt = attempt(&original.client().await);
    let client = replacement.client().await;
    let result = client
        .exchange_code(
            &attempt,
            attempt.state(),
            "code",
            &ClientAuthentication::ClientSecretBasic(secret()),
        )
        .await;
    assert!(matches!(result, Err(OidcError::AttemptIssuerMismatch)));
    assert!(replacement.requests(TOKEN_PATH).is_empty());
    assert!(matches!(
        client.verify_id_token("token", &attempt).await,
        Err(OidcError::AttemptIssuerMismatch)
    ));
}

#[tokio::test]
async fn refresh_uses_the_registered_client_authentication_and_accepts_rotation() {
    let provider = Provider::new().await;
    let client = provider.client().await;
    let id = ClientId::try_new("console").expect("client ID");
    let original = SecretString::from("opaque+/=&");
    provider.reply(
        TOKEN_PATH,
        200,
        &json!({
            "access_token": "renewed", "token_type": "Bearer", "expires_in": 300,
            "refresh_token": "rotated"
        }),
    );
    for authentication in [
        ClientAuthentication::Public,
        ClientAuthentication::ClientSecretBasic(secret()),
        ClientAuthentication::ClientSecretPost(secret()),
    ] {
        let tokens = client
            .refresh_token(&id, &original, &authentication)
            .await
            .expect("refresh");
        assert!(tokens.access_token.expose_secret() == "renewed");
        assert!(tokens.refresh_token.expect("rotated token").expose_secret() == "rotated");
        assert_eq!(tokens.expires_in, Some(300));
        assert!(tokens.id_token.is_none());
        let request = provider.requests(TOKEN_PATH).pop().expect("token request");
        let grant = "grant_type=refresh_token&refresh_token=opaque%2B%2F%3D%26";
        match authentication {
            ClientAuthentication::Public => {
                assert!(request.authorization.is_none());
                assert!(request.body == format!("{grant}&client_id=console"));
            }
            ClientAuthentication::ClientSecretBasic(_) => {
                let expected = STANDARD.encode("console:s3cret%3A%2F%2B+value");
                assert!(request.authorization == Some(format!("Basic {expected}")));
                assert!(request.body == grant);
            }
            ClientAuthentication::ClientSecretPost(_) => {
                assert!(request.authorization.is_none());
                assert!(request.body == format!("{grant}&client_id=console&client_secret=s3cret%3A%2F%2B+value"));
            }
        }
    }
}

#[tokio::test]
async fn refresh_can_omit_the_rotated_token() {
    let provider = Provider::new().await;
    provider.reply(
        TOKEN_PATH,
        200,
        &json!({"access_token":"renewed", "token_type":"Bearer"}),
    );
    let client = provider.client().await;
    let id = ClientId::try_new("console").expect("client ID");
    let original = SecretString::from("original");
    let tokens = client
        .refresh_token(&id, &original, &ClientAuthentication::Public)
        .await
        .expect("refresh");
    assert!(tokens.refresh_token.is_none());
}

#[tokio::test]
async fn refresh_rejects_a_blank_replacement_token() {
    let provider = Provider::new().await;
    let client = provider.client().await;
    let id = ClientId::try_new("console").expect("client ID");
    let original = SecretString::from("original");
    for blank in ["", "  "] {
        provider.reply(
            TOKEN_PATH,
            200,
            &json!({"access_token":"renewed", "token_type":"Bearer", "refresh_token":blank}),
        );
        let result = client
            .refresh_token(&id, &original, &ClientAuthentication::Public)
            .await;
        assert!(matches!(result, Err(OidcError::MissingRefreshToken)));
    }
}

#[tokio::test]
async fn blank_refresh_token_is_rejected_before_sending_credentials() {
    let provider = Provider::new().await;
    let client = provider.client().await;
    let id = ClientId::try_new("console").expect("client ID");
    for blank in ["", "  "] {
        let result = client
            .refresh_token(
                &id,
                &SecretString::from(blank),
                &ClientAuthentication::ClientSecretBasic(secret()),
            )
            .await;
        assert!(matches!(result, Err(OidcError::MissingRefreshToken)));
    }
    assert!(provider.requests(TOKEN_PATH).is_empty());
}

#[tokio::test]
async fn refresh_rejects_failed_malformed_and_oversized_responses() {
    let provider = Provider::new().await;
    let client = provider.client().await;
    let id = ClientId::try_new("console").expect("client ID");
    let original = SecretString::from("original");
    let refresh = || client.refresh_token(&id, &original, &ClientAuthentication::Public);
    provider.reply(
        TOKEN_PATH,
        400,
        &json!({"error":"invalid_grant", "error_description":"private"}),
    );
    let error = refresh().await.expect_err("rejected grant");
    assert!(matches!(error, OidcError::HttpStatus(reqwest::StatusCode::BAD_REQUEST)));
    assert!(!format!("{error:?}").contains("private"));
    provider.reply(TOKEN_PATH, 200, &json!({"token_type":"Bearer"}));
    assert!(matches!(refresh().await, Err(OidcError::TokenResponse(_))));
    provider.reply(
        TOKEN_PATH,
        200,
        &json!({"access_token":"a".repeat(1024 * 1024), "token_type":"Bearer"}),
    );
    assert!(matches!(refresh().await, Err(OidcError::ResponseTooLarge)));
}
