#![cfg(feature = "json")]
#![allow(clippy::expect_used)]

use trogon_claims::{ClaimType, RawClaims, RequiredClaim, WellKnownClaim};

#[test]
fn rejects_ambiguous_or_blank_requirements() {
    for input in [
        "",
        "groups",
        "=member",
        "groups=",
        " group=member",
        "group =member",
        "  =member",
        "group\tname=member",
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
fn configured_rule_preserves_internal_spaces_and_splits_only_once() {
    let rule = "team name=team A=B".parse::<RequiredClaim>().expect("configured rule");
    for (json, matches) in [
        (r#"{"team name":"team A=B"}"#, true),
        (r#"{"team  name":"team A=B"}"#, false),
        (r#"{"team name":"team A"}"#, false),
    ] {
        let claims = RawClaims::from_slice(json.as_bytes()).expect("claims");
        assert_eq!(rule.matches(&claims), matches, "{json}");
    }
}

#[test]
fn typed_rule_matches_literal_names_and_values() {
    let name = ClaimType::try_new(" team = name ").expect("custom claim");
    let rule = RequiredClaim::new(name, " member ".into());
    for (json, matches) in [
        (r#"{" team = name ":[" member "]}"#, true),
        (r#"{"team = name":" member "}"#, false),
        (r#"{" team = name ":"member"}"#, false),
    ] {
        let claims = RawClaims::from_slice(json.as_bytes()).expect("claims");
        assert_eq!(rule.matches(&claims), matches, "{json}");
    }
}

#[test]
fn an_empty_string_is_distinct_from_a_missing_or_null_claim() {
    let rule = RequiredClaim::new(WellKnownClaim::Groups.into(), "".into());
    for (json, matches) in [(r#"{"groups":""}"#, true), (r#"{"groups":null}"#, false), ("{}", false)] {
        let claims = RawClaims::from_slice(json.as_bytes()).expect("claims");
        assert_eq!(rule.matches(&claims), matches, "{json}");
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
