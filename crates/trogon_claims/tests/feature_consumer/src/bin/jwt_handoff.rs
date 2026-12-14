use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde_json::value::RawValue;
use trogon_claims::{
    ingest::jwt_payload_from_json, AuthenticationType, ClaimValue, ClaimValueError, DynamicClaims, Identity,
    IngestError, IngestProfile, NameClaimType, RawClaims, RawClaimsError, RoleClaimType, WellKnownClaim,
};

fn handoff(json: &str) -> Result<RawClaims, IngestError> {
    let mut key = [0; 32];
    getrandom::fill(&mut key).unwrap();
    let payload: &RawValue = serde_json::from_str(json).unwrap();
    let compact = encode(&Header::default(), &payload, &EncodingKey::from_secret(&key)).unwrap();
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_audience(&["reader-api"]);
    let token = decode::<Box<RawValue>>(compact, &DecodingKey::from_secret(&key), &validation).unwrap();
    jwt_payload_from_json(&token.claims)
}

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
