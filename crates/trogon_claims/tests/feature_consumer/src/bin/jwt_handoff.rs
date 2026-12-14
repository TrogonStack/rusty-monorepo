mod jwt;

use jwt::handoff;
use trogon_claims::{
    AuthenticationType, ClaimValue, ClaimValueError, DynamicClaims, Identity, IngestError, IngestProfile,
    NameClaimType, RawClaimsError, RoleClaimType, WellKnownClaim,
};

fn main() {
    let raw =
        handoff(r#"{"iss":"example","sub":"reader","exp":4102444800,"aud":["reader-api","audit-api"],"exact":9007199254740993,"custom":{"x":1.00}}"#)
            .unwrap();
    assert_eq!(raw.get_named("exact").unwrap().number_text(), Some("9007199254740993"));
    assert_eq!(raw.get_named("custom").unwrap().as_str(), r#"{"x":1.00}"#);
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let ingested = Identity::<DynamicClaims>::ingest(&raw, &profile).unwrap();
    assert_eq!(ingested.identity().name(), Some("reader"));
    let aud = WellKnownClaim::Aud.into();
    let audiences: Vec<_> = ingested
        .identity()
        .find_all(&aud)
        .map(|claim| match claim.value() {
            ClaimValue::Text(value) => value.as_str(),
            _ => panic!("expected an audience string"),
        })
        .collect();
    assert_eq!(audiences, ["reader-api", "audit-api"]);
    assert_eq!(
        ingested
            .identity()
            .find_first(&"exact".parse().unwrap())
            .unwrap()
            .value(),
        &ClaimValue::Integer(9_007_199_254_740_993),
    );
    assert!(matches!(
        handoff(r#"{"iss":"example","sub":"reader","exp":4102444800,"aud":"reader-api","extra":1,"extra":2}"#),
        Err(IngestError::Malformed(RawClaimsError::Duplicate { .. }))
    ));
    assert!(matches!(
        handoff(r#"{"iss":"invalid issuer:bad","sub":"reader","exp":4102444800,"aud":"reader-api"}"#),
        Err(IngestError::Claim {
            kind: ClaimValueError::InvalidStringOrUri,
            ..
        })
    ));
}
