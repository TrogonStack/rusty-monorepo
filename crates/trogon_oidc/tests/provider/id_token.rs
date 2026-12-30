use std::time::Duration;

use jsonwebtoken::jwk::KeyAlgorithm;
use jsonwebtoken::Algorithm;
use serde_json::json;
use tokio::time;
use trogon_oidc::{ClaimMatcher, ClaimPolicy, ClaimType, OidcError, WellKnownClaim};

use crate::support::{attempt, jwks, Provider, SigningKey};

const JWKS_PATH: &str = "/jwks";

/// Move past the JWKS refresh interval without letting paused time expire
/// in-flight requests.
async fn pass_refresh_interval() {
    time::pause();
    time::advance(Duration::from_secs(11)).await;
    time::resume();
}

#[tokio::test]
async fn verifies_signature_nonce_and_audience() {
    let provider = Provider::new().await;
    let key = SigningKey::new("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let claims = provider.claims(&attempt);

    let verified = client
        .verify_id_token(&key.sign(&claims), &attempt)
        .await
        .expect("verify token");
    assert_eq!(verified.subject, "user-42");

    let mut wrong_nonce = claims.clone();
    wrong_nonce["nonce"] = json!("other");
    assert!(matches!(
        client.verify_id_token(&key.sign(&wrong_nonce), &attempt).await,
        Err(OidcError::InvalidIdToken)
    ));

    let mut wrong_audience = claims.clone();
    wrong_audience["aud"] = json!("other");
    assert!(matches!(
        client.verify_id_token(&key.sign(&wrong_audience), &attempt).await,
        Err(OidcError::IdTokenVerification(_))
    ));

    let impostor = SigningKey::new("current");
    assert!(matches!(
        client.verify_id_token(&impostor.sign(&claims), &attempt).await,
        Err(OidcError::IdTokenVerification(_))
    ));
}

#[tokio::test]
async fn only_refresh_allows_omitting_the_original_nonce() {
    let provider = Provider::new().await;
    let key = SigningKey::new("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let policy = ClaimPolicy::default();
    let mut claims = provider.claims(&attempt);
    let original = client
        .verify_id_token_with_policy(&key.sign(&claims), &attempt, &policy)
        .await
        .expect("initial login");

    claims["exp"] = json!(jsonwebtoken::get_current_timestamp() + 1200);
    let renewed = client
        .verify_refreshed_id_token(&key.sign(&claims), &original, &policy)
        .await
        .expect("matching nonce");
    assert!(renewed.claims().expires_at > original.claims().expires_at);

    claims.as_object_mut().expect("claims").remove("nonce");
    let without_nonce = key.sign(&claims);
    assert!(matches!(
        client
            .verify_id_token_with_policy(&without_nonce, &attempt, &policy)
            .await,
        Err(OidcError::InvalidIdToken)
    ));
    client
        .verify_refreshed_id_token(&without_nonce, &original, &policy)
        .await
        .expect("refresh without a nonce");

    claims["nonce"] = json!("another-login");
    assert!(matches!(
        client
            .verify_refreshed_id_token(&key.sign(&claims), &original, &policy)
            .await,
        Err(OidcError::InvalidIdToken)
    ));
}

#[tokio::test]
async fn refresh_preserves_the_original_identity_and_rechecks_signature_and_policy() {
    let provider = Provider::new().await;
    let key = SigningKey::new("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let policy = ClaimPolicy::default().require(ClaimMatcher::new(WellKnownClaim::Groups, "operators"));
    let mut claims = provider.claims(&attempt);
    claims["groups"] = json!(["operators"]);
    claims["azp"] = json!("console");
    claims["auth_time"] = json!(jsonwebtoken::get_current_timestamp() - 60);
    let original = client
        .verify_id_token_with_policy(&key.sign(&claims), &attempt, &policy)
        .await
        .expect("initial login");
    claims.as_object_mut().expect("claims").remove("nonce");
    let refresh = async |claims: &serde_json::Value| {
        client
            .verify_refreshed_id_token(&key.sign(claims), &original, &policy)
            .await
    };
    refresh(&claims).await.expect("same identity and policy");

    for (name, value) in [
        ("iss", json!("https://other.example")),
        ("sub", json!("user-43")),
        ("aud", json!(["console", "additional-client"])),
        ("azp", json!("other-client")),
        ("auth_time", json!(1)),
        ("groups", json!(["auditors"])),
        ("exp", json!(1)),
    ] {
        let mut changed = claims.clone();
        changed[name] = value;
        assert!(refresh(&changed).await.is_err(), "accepted changed {name}");
    }
    let mut missing_party = claims.clone();
    missing_party.as_object_mut().expect("claims").remove("azp");
    assert!(matches!(refresh(&missing_party).await, Err(OidcError::InvalidIdToken)));

    let impostor = SigningKey::new("current");
    assert!(matches!(
        client
            .verify_refreshed_id_token(&impostor.sign(&claims), &original, &policy)
            .await,
        Err(OidcError::IdTokenVerification(_))
    ));
}

#[tokio::test]
async fn verifies_requirements_on_the_original_signed_claims() {
    let provider = Provider::new().await;
    let key = SigningKey::new("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let mut claims = provider.claims(&attempt);
    let otp = "amr=otp".parse::<ClaimMatcher>().expect("authentication method");
    let policy = ClaimPolicy::default().require(otp);
    let verify = async |claims: &serde_json::Value, policy: &ClaimPolicy| {
        client
            .verify_id_token_with_policy(&key.sign(claims), &attempt, policy)
            .await
    };
    assert!(matches!(verify(&claims, &policy).await, Err(OidcError::InvalidIdToken)));
    claims["amr"] = json!(["pwd", "otp"]);
    let verified = verify(&claims, &policy).await.expect("method is present");
    assert_eq!(verified.claims().subject, "user-42");
    assert_eq!(verified.raw_claims().verified_email(), None);
    let policy = policy.require_verified_email();
    assert!(matches!(verify(&claims, &policy).await, Err(OidcError::InvalidIdToken)));

    claims["email"] = json!("user@example");
    claims["email_verified"] = json!(true);
    let verified = verify(&claims, &policy).await.expect("both requirements met");
    assert_eq!(
        verified.raw_claims().verified_email().expect("email").as_str(),
        "user@example"
    );
    claims["amr"] = json!(["pwd"]);
    assert!(matches!(verify(&claims, &policy).await, Err(OidcError::InvalidIdToken)));
    let name = ClaimType::try_new("team = name").expect("custom claim");
    let team = ClaimMatcher::new(name, " operators ");
    let policy = ClaimPolicy::default().require(team);
    claims["team = name"] = json!("operators");
    assert!(matches!(verify(&claims, &policy).await, Err(OidcError::InvalidIdToken)));
    claims["team = name"] = json!(" operators ");
    verify(&claims, &policy).await.expect("exact custom claim");
    let policy = ClaimPolicy::default().require_verified_email();
    verify(&claims, &policy).await.expect("email alone");
    claims["nonce"] = json!("different");
    assert!(matches!(verify(&claims, &policy).await, Err(OidcError::InvalidIdToken)));
}

#[tokio::test]
async fn requires_every_match_in_the_same_signed_id_token() {
    let provider = Provider::new().await;
    let key = SigningKey::new("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let policy = ClaimPolicy::default()
        .require(ClaimMatcher::new(WellKnownClaim::Groups, "operators"))
        .require_verified_email()
        .require(ClaimMatcher::new(WellKnownClaim::Amr, "otp"))
        .require(ClaimMatcher::new(WellKnownClaim::Groups, "auditors"));

    let mut claims = provider.claims(&attempt);
    claims["groups"] = json!(["auditors", "operators"]);
    claims["amr"] = json!(["pwd", "otp"]);
    claims["email"] = json!("user@example");
    claims["email_verified"] = json!(true);
    let verify = async |claims: &serde_json::Value| {
        client
            .verify_id_token_with_policy(&key.sign(claims), &attempt, &policy)
            .await
    };
    verify(&claims).await.expect("every requirement satisfied");

    for (name, value) in [
        ("groups", json!(["auditors"])),
        ("groups", json!(["operators"])),
        ("groups", json!(["operators", "auditors", false])),
        ("amr", json!(["pwd"])),
        ("email_verified", json!(false)),
    ] {
        let mut partial = claims.clone();
        partial[name] = value;
        assert!(
            matches!(verify(&partial).await, Err(OidcError::InvalidIdToken)),
            "{name}"
        );
    }
    claims.as_object_mut().expect("claims").remove("groups");
    assert!(matches!(verify(&claims).await, Err(OidcError::InvalidIdToken)));
}

#[tokio::test]
async fn every_rsa_signature_is_verified_unless_the_key_names_another() {
    let provider = Provider::new().await;
    let mut key = SigningKey::rsa("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let pending = attempt(&client);
    let claims = provider.claims(&pending);
    for algorithm in [
        Algorithm::RS256,
        Algorithm::RS384,
        Algorithm::RS512,
        Algorithm::PS256,
        Algorithm::PS384,
        Algorithm::PS512,
    ] {
        key.header.alg = algorithm;
        client
            .verify_id_token(&key.sign(&claims), &pending)
            .await
            .unwrap_or_else(|error| panic!("{algorithm:?}: {error}"));
    }

    key.public.common.key_algorithm = Some(KeyAlgorithm::RS256);
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    assert!(matches!(
        client.verify_id_token(&key.sign(&claims), &pending).await,
        Err(OidcError::InvalidSigningKey)
    ));
}

#[tokio::test]
async fn type_header_may_be_absent_but_not_different() {
    let provider = Provider::new().await;
    let mut key = SigningKey::new("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let claims = provider.claims(&attempt);

    key.header.typ = None;
    client
        .verify_id_token(&key.sign(&claims), &attempt)
        .await
        .expect("verify token without typ");

    key.header.typ = Some("at+jwt".to_owned());
    assert!(matches!(
        client.verify_id_token(&key.sign(&claims), &attempt).await,
        Err(OidcError::InvalidIdToken)
    ));
}

#[tokio::test]
async fn not_before_is_enforced_when_present() {
    let provider = Provider::new().await;
    let key = SigningKey::new("current");
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let mut claims = provider.claims(&attempt);
    claims["nbf"] = json!(jsonwebtoken::get_current_timestamp() + 300);
    assert!(matches!(
        client.verify_id_token(&key.sign(&claims), &attempt).await,
        Err(OidcError::IdTokenVerification(_))
    ));
}

#[tokio::test]
async fn missing_key_id_is_accepted_only_for_a_single_eligible_key() {
    let mut key = SigningKey::new("current");
    key.header.kid = None;
    let other = SigningKey::new("other");

    let provider = Provider::new().await;
    provider.reply(JWKS_PATH, 200, &jwks(&[&key]));
    let client = provider.client().await;
    let pending = attempt(&client);
    let token = key.sign(&provider.claims(&pending));
    client
        .verify_id_token(&token, &pending)
        .await
        .expect("verify against the only key");

    provider.reply(JWKS_PATH, 200, &jwks(&[&key, &other]));
    let client = provider.client().await;
    assert!(matches!(
        client.verify_id_token(&token, &pending).await,
        Err(OidcError::MissingKeyId)
    ));
}

#[tokio::test]
async fn unknown_key_id_refreshes_once_per_interval() {
    let provider = Provider::new().await;
    let old = SigningKey::new("old");
    let new = SigningKey::new("new");
    let newest = SigningKey::new("newest");
    provider.reply(JWKS_PATH, 200, &jwks(&[&old]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let claims = provider.claims(&attempt);
    client
        .verify_id_token(&old.sign(&claims), &attempt)
        .await
        .expect("verify with the old key");

    provider.reply(JWKS_PATH, 200, &jwks(&[&new]));
    client
        .verify_id_token(&new.sign(&claims), &attempt)
        .await
        .expect("a rotation right after the first fetch is picked up");
    assert_eq!(provider.requests(JWKS_PATH).len(), 2);

    provider.reply(JWKS_PATH, 200, &jwks(&[&newest]));
    let rotated = newest.sign(&claims);
    assert!(matches!(
        client.verify_id_token(&rotated, &attempt).await,
        Err(OidcError::UnknownKeyId)
    ));
    assert_eq!(provider.requests(JWKS_PATH).len(), 2);

    pass_refresh_interval().await;
    let (first, second) = tokio::join!(
        client.verify_id_token(&rotated, &attempt),
        client.verify_id_token(&rotated, &attempt)
    );
    first.expect("verify with the new key");
    second.expect("verify with the shared refresh");
    assert_eq!(provider.requests(JWKS_PATH).len(), 3);

    assert!(matches!(
        client.verify_id_token(&old.sign(&claims), &attempt).await,
        Err(OidcError::UnknownKeyId)
    ));
}

#[tokio::test]
async fn replaced_sole_key_is_picked_up_without_a_key_id() {
    let provider = Provider::new().await;
    let mut old = SigningKey::new("old");
    let mut new = SigningKey::new("new");
    old.header.kid = None;
    new.header.kid = None;
    provider.reply(JWKS_PATH, 200, &jwks(&[&old]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let claims = provider.claims(&attempt);
    client
        .verify_id_token(&old.sign(&claims), &attempt)
        .await
        .expect("verify with the old key");

    let mut expired = claims.clone();
    expired["exp"] = json!(1);
    assert!(matches!(
        client.verify_id_token(&old.sign(&expired), &attempt).await,
        Err(OidcError::IdTokenVerification(_))
    ));
    assert_eq!(provider.requests(JWKS_PATH).len(), 1, "claim failures do not refresh");

    provider.reply(JWKS_PATH, 200, &jwks(&[&new]));
    client
        .verify_id_token(&new.sign(&claims), &attempt)
        .await
        .expect("verify with the replacement key");
    assert!(matches!(
        client.verify_id_token(&old.sign(&claims), &attempt).await,
        Err(OidcError::IdTokenVerification(_))
    ));
    assert_eq!(provider.requests(JWKS_PATH).len(), 2);
}

#[tokio::test]
async fn abandoned_refresh_counts_toward_the_interval() {
    let provider = Provider::new().await;
    let old = SigningKey::new("old");
    let new = SigningKey::new("new");
    provider.reply(JWKS_PATH, 200, &jwks(&[&old]));
    let client = provider.client().await;
    let attempt = attempt(&client);
    let claims = provider.claims(&attempt);
    let current = old.sign(&claims);
    let rotated = new.sign(&claims);
    client
        .verify_id_token(&current, &attempt)
        .await
        .expect("verify with the old key");

    provider.reply(JWKS_PATH, 200, &jwks(&[&old, &new]));
    tokio::select! {
        biased;
        () = provider.received(JWKS_PATH, 2) => {}
        _ = client.verify_id_token(&rotated, &attempt) => panic!("the refresh was not abandoned"),
    }
    assert!(matches!(
        client.verify_id_token(&rotated, &attempt).await,
        Err(OidcError::JwksUnavailable)
    ));
    client
        .verify_id_token(&current, &attempt)
        .await
        .expect("cached keys stay usable");
    assert_eq!(provider.requests(JWKS_PATH).len(), 2);

    pass_refresh_interval().await;
    client
        .verify_id_token(&rotated, &attempt)
        .await
        .expect("verify with the new key");
}

#[tokio::test]
async fn abandoned_first_fetch_does_not_block_the_next_login() {
    let provider = Provider::new().await;
    provider.reply(JWKS_PATH, 200, &jwks(&[&SigningKey::new("current")]));
    let client = provider.client().await;
    tokio::select! {
        biased;
        () = provider.received(JWKS_PATH, 1) => {}
        _ = client.fetch_jwks_json() => panic!("the fetch was not abandoned"),
    }
    client.fetch_jwks_json().await.expect("next login fetches the keys");
}

#[tokio::test]
async fn concurrent_cold_misses_share_one_request() {
    let provider = Provider::new().await;
    provider.reply(JWKS_PATH, 200, &jwks(&[&SigningKey::new("current")]));
    let client = provider.client().await;
    let (first, second, third) = tokio::join!(
        client.fetch_jwks_json(),
        client.fetch_jwks_json(),
        client.fetch_jwks_json()
    );
    first.expect("first caller");
    second.expect("second caller");
    third.expect("third caller");
    assert_eq!(provider.requests(JWKS_PATH).len(), 1);
}

#[tokio::test]
async fn failed_key_request_is_not_repeated_until_the_interval_passes() {
    let provider = Provider::new().await;
    provider.reply(JWKS_PATH, 503, &json!({}));
    let client = provider.client().await;
    assert!(matches!(client.fetch_jwks_json().await, Err(OidcError::HttpStatus(_))));
    assert!(matches!(
        client.fetch_jwks_json().await,
        Err(OidcError::JwksUnavailable)
    ));
    assert_eq!(provider.requests(JWKS_PATH).len(), 1);

    provider.reply(JWKS_PATH, 200, &jwks(&[&SigningKey::new("current")]));
    pass_refresh_interval().await;
    client.fetch_jwks_json().await.expect("provider recovered");
}

#[tokio::test]
async fn key_set_json_is_returned_as_the_provider_sent_it() {
    let provider = Provider::new().await;
    let mut document = jwks(&[&SigningKey::new("current")]);
    document["keys"][0]["alg"] = json!("ES512");
    document["keys"][0]["vendor"] = json!("kept");
    provider.reply(JWKS_PATH, 200, &document);
    let client = provider.client().await;
    assert_eq!(client.fetch_jwks_json().await.expect("key set"), document);
}
