use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::json;
use trogon_oidc::{ClientAuthentication, ClientSecret, OidcError};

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
