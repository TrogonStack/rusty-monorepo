use reqwest::Url;
use serde_json::value::RawValue;

use super::{discovery_url, parse_id_token_claims, OidcError};

#[test]
fn discovery_preserves_an_issuer_path() {
    let cases = [
        (
            "https://issuer.example/tenant",
            "https://issuer.example/tenant/.well-known/openid-configuration",
        ),
        (
            "https://issuer.example",
            "https://issuer.example/.well-known/openid-configuration",
        ),
    ];
    for (issuer, expected) in cases {
        let issuer = Url::parse(issuer).expect("issuer");
        assert_eq!(discovery_url(&issuer).expect("discovery").as_str(), expected);
    }
}

#[test]
fn rejects_duplicate_id_token_claims_before_typed_deserialization() {
    let raw: Box<RawValue> =
        serde_json::from_str(r#"{"iss":"https://issuer.example","iss":"https://issuer.example","sub":"user"}"#)
            .expect("raw JSON");
    assert!(matches!(parse_id_token_claims(&raw), Err(OidcError::IdTokenPayload(_))));
}
