#![cfg(feature = "json")]
#![allow(clippy::expect_used)]

use trogon_claims::{RawClaims, RequiredClaim};

#[test]
fn rejects_ambiguous_or_blank_requirements() {
    for input in [
        "",
        "groups",
        "=member",
        "groups=",
        "group name=member",
        "groups= member",
        "groups=member ",
        "groups=m\nember",
        "g\0roups=member",
        "groups=\u{2003}",
    ] {
        assert!(input.parse::<RequiredClaim>().is_err(), "{input:?}");
    }
}

#[test]
fn matches_decoded_text_in_a_single_claim_or_flat_array() {
    let required = "https://id.example/groups=équipe A=B"
        .parse::<RequiredClaim>()
        .expect("claim requirement");
    for json in [
        r#"{"https://id.example/groups":"équipe A=B"}"#,
        r#"{"https://id.example/gr\u006fups":["other","\u00e9quipe A=B",""]}"#,
    ] {
        let claims = RawClaims::from_slice(json.as_bytes()).expect("claims");
        assert!(required.matches(&claims), "{json}");
    }
}

#[test]
fn rejects_missing_inexact_or_malformed_claims() {
    let required = "groups=member".parse::<RequiredClaim>().expect("claim requirement");
    for json in [
        r#"{"roles":"member"}"#,
        r#"{"Groups":"member"}"#,
        r#"{"groups":"Member"}"#,
        r#"{"groups":["member-admin"]}"#,
        r#"{"groups":null}"#,
        r#"{"groups":false}"#,
        r#"{"groups":{"role":"member"}}"#,
        r#"{"groups":[]}"#,
        r#"{"groups":[["member"]]}"#,
        r#"{"groups":[false,"member"]}"#,
        r#"{"groups":["member",1]}"#,
        r#"{"groups":["member",null]}"#,
        r#"{"groups":["member",{}]}"#,
        r#"{"groups":["member",[]]}"#,
    ] {
        let claims = RawClaims::from_slice(json.as_bytes()).expect("claims");
        assert!(!required.matches(&claims), "{json}");
    }
}

#[test]
fn verified_email_requires_both_typed_assertions_in_one_payload() {
    for json in [
        r#"{"email":"user@example"}"#,
        r#"{"email_verified":true}"#,
        r#"{"email":"user@example","email_verified":false}"#,
        r#"{"email":"user@example","email_verified":"true"}"#,
        r#"{"email":"user@example","email_verified":[true]}"#,
        r#"{"email":["user@example"],"email_verified":true}"#,
        r#"{"email":"  ","email_verified":true}"#,
    ] {
        let claims = RawClaims::from_slice(json.as_bytes()).expect("claims");
        assert_eq!(claims.verified_email(), None, "{json}");
    }
    let claims = RawClaims::from_slice(br#"{"email":"user@example","email_verified":true}"#).expect("claims");
    assert_eq!(claims.verified_email().expect("email").as_str(), "user@example");
}
