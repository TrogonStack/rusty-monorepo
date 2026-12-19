mod support;

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{Algorithm, DecodingKey};
use rcgen::{KeyPair, RsaKeySize, PKCS_RSA_SHA256};
use serde_json::{json, Value};
use tokio::time::sleep;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::SignatureScheme;
use trogon_claims::{
    AuthenticatedPrincipal, ClaimType, ClaimValue, NameClaimType, RoleClaimType, RoleName, WellKnownClaim,
};
use trogon_claims_jwt::{ConfigurationError, JwksConfig, JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::{AuthenticationError, BearerAuth};

use support::{claims, headers, Issuer, Server};

async fn pass_refresh_interval() {
    sleep(Duration::from_millis(510)).await;
}

#[test]
fn configuration_requires_trust_https_and_bounded_refresh() {
    let config = JwksConfig {
        issuer: "https://issuer.example",
        audience: "documents",
        jwks_url: "https://issuer.example/keys",
        signing_algorithm: SigningAlgorithm::Rs256,
        name_claim_type: NameClaimType::new(WellKnownClaim::Sub.into()),
        role_claim_type: RoleClaimType::new(WellKnownClaim::Roles.into()),
    };
    for blank in ["", " \t"] {
        for settings in [
            JwksConfig {
                issuer: blank,
                ..config.clone()
            },
            JwksConfig {
                audience: blank,
                ..config.clone()
            },
        ] {
            assert!(
                matches!(
                    JwksVerifier::builder(settings).build(),
                    Err(ConfigurationError::MissingTrust)
                ),
                "issuer and audience must both be nonblank"
            );
        }
    }
    for jwks_url in [
        "",
        "http://issuer.example/keys",
        "https://user@issuer.example",
        "https://issuer.example/#fragment",
    ] {
        assert!(
            matches!(
                JwksVerifier::builder(JwksConfig {
                    jwks_url,
                    ..config.clone()
                })
                .build(),
                Err(ConfigurationError::InvalidSource)
            ),
            "invalid source"
        );
    }
    let builder = || JwksVerifier::builder(config.clone());
    for invalid in [
        builder().timeout(Duration::ZERO),
        builder().cache_ttl(Duration::ZERO),
        builder().refresh_interval(Duration::ZERO),
        builder()
            .cache_ttl(Duration::from_secs(1))
            .refresh_interval(Duration::from_secs(2)),
    ] {
        assert!(
            matches!(invalid.build(), Err(ConfigurationError::InvalidTiming)),
            "timings must be positive and the refresh interval cannot exceed the cache lifetime"
        );
    }
}

#[tokio::test]
async fn concurrent_requests_share_keys_and_get_their_own_principals() {
    let issuer = Issuer::new("a");
    let server = Server::new(&issuer.body()).await;
    let auth = server.auth();
    assert_eq!(server.calls(), 0, "building the verifier must not fetch keys");
    let first = issuer.sign(&claims());
    let mut next = claims();
    next["sub"] = json!("editor");
    let second = issuer.sign(&next);
    let (first, second) = tokio::join!(auth.authenticate(&first), auth.authenticate(&second));
    let reader = first.expect("accepted reader");
    assert_eq!(reader.name(), Some("reader"));
    assert!(
        reader.is_in_role(&RoleName::try_new("member").expect("role")),
        "role projected"
    );
    assert_eq!(second.expect("accepted editor").name(), Some("editor"));
    assert_eq!(server.calls(), 1);
}

#[tokio::test]
async fn issuer_selectors_control_display_and_roles_without_changing_the_key() {
    let issuer = Issuer::new("a");
    let server = Server::new(&issuer.body()).await;
    let permissions = "https://issuer.example/permissions";
    let verifier = JwksVerifier::builder(JwksConfig {
        issuer: "https://issuer.example",
        audience: "documents",
        jwks_url: &server.url,
        signing_algorithm: SigningAlgorithm::Es256,
        name_claim_type: NameClaimType::new(WellKnownClaim::PreferredUsername.into()),
        role_claim_type: RoleClaimType::new(ClaimType::try_new(permissions).expect("claim name")),
    })
    .trusted_root_der(server.root_der())
    .build()
    .expect("issuer settings");
    let auth = BearerAuth::new(verifier);
    let mut payload = claims();
    payload["preferred_username"] = json!("alex");
    payload[permissions] = json!(["reviewer"]);
    payload["groups"] = json!(["unrelated"]);
    let reviewer = RoleName::try_new("reviewer").expect("role");
    let member = RoleName::try_new("member").expect("role");
    let request = issuer.sign(&payload);
    let principal = auth.authenticate(&request).await.expect("valid token");
    let principal = AuthenticatedPrincipal::try_new(principal).expect("authenticated primary");
    assert_eq!(principal.key().sub().as_str(), "reader");
    assert_eq!(principal.name(), Some("alex"));
    assert!(principal.is_in_role(&reviewer), "selected custom role");
    assert!(!principal.is_in_role(&member), "standard roles are unselected");
    assert!(
        !principal.is_in_role(&RoleName::try_new("unrelated").expect("role")),
        "groups are unselected"
    );

    let unselected = auth.authenticate(&issuer.sign(&claims())).await.expect("valid token");
    let unselected = AuthenticatedPrincipal::try_new(unselected).expect("authenticated primary");
    assert_eq!(unselected.key(), principal.key());
    assert_eq!(unselected.name(), None, "no fallback to sub");
    assert!(!unselected.is_in_role(&member), "no fallback to roles");

    let standard = server.auth().authenticate(&request).await.expect("valid token");
    let standard = AuthenticatedPrincipal::try_new(standard).expect("authenticated primary");
    assert_eq!(standard.key(), principal.key());
    assert_eq!(standard.name(), Some("reader"));
    assert!(standard.is_in_role(&member), "separate verifier selects roles");
    assert!(!standard.is_in_role(&reviewer), "verifiers do not share selectors");
}

#[tokio::test]
async fn verifies_rs256_only_when_configured() {
    let pair = KeyPair::generate_rsa_for(&PKCS_RSA_SHA256, RsaKeySize::_2048).expect("generate RSA key");
    let mut public = Jwk::from_decoding_key(
        &DecodingKey::from_rsa_der(pair.public_key_raw()),
        Some(Algorithm::RS256),
    )
    .expect("public key");
    public.common.key_id = Some("a".into());
    let server = Server::new(&json!({"keys": [public]}).to_string()).await;
    let key = aws_lc_rs::sign::any_supported_type(&PrivatePkcs8KeyDer::from(pair.serialize_der()).into())
        .expect("read RSA key");
    let signer = key
        .choose_scheme(&[SignatureScheme::RSA_PKCS1_SHA256])
        .expect("RSA signer");
    let header = json!({"alg":"RS256","typ":"at+jwt","kid":"a"});
    let message = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims().to_string())
    );
    let signature = signer.sign(message.as_bytes()).expect("sign RSA fixture");
    let request = headers(&format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature)));
    assert_eq!(
        server.auth().authenticate(&request).await.err(),
        Some(AuthenticationError::Invalid)
    );
    assert_eq!(server.calls(), 0);
    let auth = BearerAuth::new(server.builder(SigningAlgorithm::Rs256).build().expect("RSA settings"));
    assert_eq!(
        auth.authenticate(&request).await.expect("valid RSA token").name(),
        Some("reader")
    );
}

#[tokio::test]
async fn requires_access_token_type_and_key_id_without_header_key_discovery() {
    let mut issuer = Issuer::new("a");
    let server = Server::new(&issuer.body()).await;
    let auth = server.auth();
    let header = issuer.header.clone();
    for variant in 0..4 {
        issuer.header = header.clone();
        match variant {
            0 => issuer.header.kid = None,
            1 => issuer.header.typ = Some("JWT".into()),
            2 => issuer.header.jku = Some("https://other.example/keys".into()),
            _ => issuer.header.crit = Some(vec!["extension".into()]),
        }
        assert_eq!(
            auth.authenticate(&issuer.sign(&claims())).await.err(),
            Some(AuthenticationError::Invalid)
        );
    }
    assert_eq!(server.calls(), 0);
    issuer.header = header;
    issuer.header.typ = Some("application/at+jwt".into());
    auth.authenticate(&issuer.sign(&claims()))
        .await
        .expect("full access token media type");
}

#[tokio::test]
async fn validates_signature_issuer_audience_subject_time_and_bearer_binding() {
    let issuer = Issuer::new("a");
    let server = Server::new(&issuer.body()).await;
    let auth = server.auth();
    let now = jsonwebtoken::get_current_timestamp();
    for (field, value) in [
        ("iss", json!("elsewhere")),
        ("iss", json!(["https://issuer.example"])),
        ("aud", json!("other")),
        ("sub", json!("")),
        ("exp", json!(now)),
        ("nbf", json!(now + 300)),
        ("nbf", json!("tomorrow")),
        ("cnf", json!({"jkt":"asserted"})),
    ] {
        let mut payload = claims();
        payload[field] = value;
        assert_eq!(
            auth.authenticate(&issuer.sign(&payload)).await.err(),
            Some(AuthenticationError::Invalid),
            "{field}"
        );
    }
    for field in ["iss", "sub", "aud", "exp"] {
        let mut payload = claims();
        payload.as_object_mut().expect("claims object").remove(field);
        assert_eq!(
            auth.authenticate(&issuer.sign(&payload)).await.err(),
            Some(AuthenticationError::Invalid),
            "missing {field}"
        );
    }
    assert_eq!(
        auth.authenticate(&Issuer::new("a").sign(&claims())).await.err(),
        Some(AuthenticationError::Invalid)
    );
    assert_eq!(server.calls(), 1);
}

#[tokio::test]
async fn lifetime_claims_must_be_individual_json_numbers() {
    let issuer = Issuer::new("a");
    let server = Server::new(&issuer.body()).await;
    let auth = server.auth();
    let mut payload = claims();
    payload["nbf"] = json!(0.25);
    payload["exp"] = json!(4_102_444_800.75);
    let principal = auth.authenticate(&issuer.sign(&payload)).await.expect("valid lifetime");
    for (claim, nanos) in [(WellKnownClaim::Nbf, 250_000_000), (WellKnownClaim::Exp, 750_000_000)] {
        let projected = principal.find_first(&claim.into()).expect("projected date");
        assert!(matches!(projected.claim().value(), ClaimValue::Timestamp(date) if date.nanos() == nanos));
        let field = claim.as_str();
        let valid = &payload[field];
        for invalid in [json!(null), json!(valid.to_string()), json!([valid]), json!({})] {
            let mut malformed = payload.clone();
            malformed[field] = invalid;
            assert_eq!(
                auth.authenticate(&issuer.sign(&malformed)).await.err(),
                Some(AuthenticationError::Invalid),
                "{field} must reject {}",
                malformed[field]
            );
        }
    }
}

#[tokio::test]
async fn rotation_replaces_retired_keys_and_misses_share_a_cooldown() {
    let old = Issuer::new("a");
    let new = Issuer::new("b");
    let server = Server::new(&old.body()).await;
    let auth = BearerAuth::new(
        server
            .builder(SigningAlgorithm::Es256)
            .cache_ttl(Duration::from_secs(60))
            .refresh_interval(Duration::from_millis(500))
            .build()
            .expect("refresh settings"),
    );
    let first = old.sign(&claims());
    let next = new.sign(&claims());
    auth.authenticate(&first).await.expect("current key");
    server.rotate(&new.body());
    pass_refresh_interval().await;
    auth.authenticate(&next).await.expect("rotated key");
    assert_eq!(
        auth.authenticate(&first).await.err(),
        Some(AuthenticationError::Invalid)
    );
    assert_eq!(server.calls(), 2);
}

#[tokio::test]
async fn expired_keys_are_unavailable_until_the_source_recovers() {
    let issuer = Issuer::new("a");
    let server = Server::new(&issuer.body()).await;
    let auth = BearerAuth::new(
        server
            .builder(SigningAlgorithm::Es256)
            .cache_ttl(Duration::from_millis(500))
            .refresh_interval(Duration::from_millis(500))
            .build()
            .expect("short cache"),
    );
    let token = issuer.sign(&claims());
    auth.authenticate(&token).await.expect("initial key");
    server.respond("HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\n\r\n".into());
    pass_refresh_interval().await;
    for _ in 0..2 {
        assert_eq!(
            auth.authenticate(&token).await.err(),
            Some(AuthenticationError::Unavailable)
        );
    }
    assert_eq!(server.calls(), 2);
    server.rotate(&issuer.body());
    pass_refresh_interval().await;
    auth.authenticate(&token).await.expect("recovered");
    assert_eq!(server.calls(), 3);
}

#[tokio::test]
async fn rejects_unusable_ambiguous_and_oversized_key_sources() {
    let issuer = Issuer::new("a");
    let token = issuer.sign(&claims());
    let server = Server::new("").await;
    let oversized = format!("{}{}", " ".repeat(65536), issuer.body());
    server.respond(format!(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        oversized.len(),
        oversized
    ));
    assert_eq!(
        server.auth().authenticate(&token).await.err(),
        Some(AuthenticationError::Unavailable)
    );
    let as_value = || serde_json::to_value(&issuer.public).expect("serialize public key");
    let replace = |name: &str, value: Value| {
        let mut key = as_value();
        key[name] = value;
        json!({"keys":[key]}).to_string()
    };
    for body in [
        "invalid".into(),
        json!({"keys":[]}).to_string(),
        json!({"keys":[as_value(),as_value()]}).to_string(),
        replace("use", json!("enc")),
        replace("key_ops", json!(["sign"])),
        replace("alg", json!("ES384")),
        oversized,
    ] {
        server.rotate(&body);
        assert_eq!(
            server.auth().authenticate(&token).await.err(),
            Some(AuthenticationError::Unavailable)
        );
    }
}

#[tokio::test]
async fn bounds_io_and_rejects_redirects() {
    let issuer = Issuer::new("a");
    let server = Server::new("").await;
    let token = issuer.sign(&claims());
    let untrusted = BearerAuth::new(
        JwksVerifier::builder(JwksConfig {
            issuer: "https://issuer.example",
            audience: "documents",
            jwks_url: &server.url,
            signing_algorithm: SigningAlgorithm::Es256,
            name_claim_type: NameClaimType::new(WellKnownClaim::Sub.into()),
            role_claim_type: RoleClaimType::new(WellKnownClaim::Roles.into()),
        })
        .build()
        .expect("system roots"),
    );
    assert_eq!(
        untrusted.authenticate(&token).await.err(),
        Some(AuthenticationError::Unavailable)
    );
    assert_eq!(server.calls(), 0);
    server.respond(format!(
        "HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\n\r\n",
        server.url
    ));
    assert_eq!(
        server.auth().authenticate(&token).await.err(),
        Some(AuthenticationError::Unavailable)
    );
    assert_eq!(server.calls(), 1);
    server.respond(String::new());
    let auth = BearerAuth::new(
        server
            .builder(SigningAlgorithm::Es256)
            .timeout(Duration::from_millis(150))
            .build()
            .expect("short timeout"),
    );
    let result = tokio::time::timeout(Duration::from_secs(3), auth.authenticate(&token))
        .await
        .expect("bounded key fetch");
    assert_eq!(result.err(), Some(AuthenticationError::Unavailable));
}
