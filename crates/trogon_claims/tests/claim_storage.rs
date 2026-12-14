#![cfg(feature = "json")]
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeSet, HashSet};

use trogon_claims::{
    AuthenticationType, Claim, ClaimText, ClaimType, ClaimValue, DynamicClaims, Identity, IdentityBuildError,
    IdentityBuilder, IngestProfile, NameClaimType, RawClaims, RoleClaimType, WellKnownClaim,
};

#[test]
fn escaped_and_unescaped_text_outlive_the_source_and_compare_by_value() {
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let raw = RawClaims::from_slice(
        br#"{"iss":"example","sub":"a\u0020b","custom":["a b","a\u0020b"],"nested":[["inner"]]}"#,
    )
    .unwrap();
    assert_eq!(raw.get_named("sub").unwrap().as_str(), r#""a\u0020b""#);
    let outer = raw.get_named("nested").unwrap().as_array().unwrap();
    assert_eq!(outer[0].as_array().unwrap()[0].as_string().unwrap(), "inner");
    let identity = Identity::<DynamicClaims>::ingest(&raw, &profile).unwrap();
    drop(raw);
    let identity = identity.identity();
    assert_eq!(identity.key().sub().as_str(), "a b");
    let mut values = vec![ClaimText::from("a b"), ClaimText::from(String::from("a b"))];
    for claim in identity.find_all(&ClaimType::try_new("custom").unwrap()) {
        if let ClaimValue::Text(value) = claim.value() {
            values.push(value.clone());
        }
    }
    assert_eq!(values.len(), 4);
    assert_eq!(values.iter().collect::<BTreeSet<_>>().len(), 1);
    assert_eq!(values.iter().collect::<HashSet<_>>().len(), 1);
}

#[test]
fn batch_construction_preserves_previous_claims_and_rejects_duplicate_keys() {
    let subject = Claim::builder(WellKnownClaim::Sub.into(), ClaimText::from("a").into()).build();
    let issuer = Claim::builder(WellKnownClaim::Iss.into(), ClaimText::from("example").into()).build();
    let builder = IdentityBuilder::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    )
    .push(subject.clone())
    .with_claims(vec![issuer]);
    assert_eq!(
        builder.clone().try_build().unwrap().as_authenticated().unwrap().name(),
        Some("a")
    );
    assert!(matches!(
        builder.with_claims(vec![subject]).try_build(),
        Err(IdentityBuildError::DuplicateSubject)
    ));
}
