#![cfg(feature = "serde")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use serde_json::{from_value, json, to_value};
use trogon_claims::session::{StoredIdentity, StoredPrincipal};
use trogon_claims::{
    ActorIssuer, ActorKey, AuthenticationContext, AuthenticationMethod, AuthenticationType, AuthorizedActor, Binding,
    Claim, ClaimPropertyKey, ClaimText, ClaimValue, ClientId, CurrentActor, Identity, IdentityBuilder, Issuer,
    NameClaimType, NumericDate, PrimaryIdentityIndex, Principal, PrincipalKind, PriorActor, RoleClaimType, RoleName,
    SubjectId, Timestamp, Unsigned63, UtcOffset, WellKnownClaim,
};
#[cfg(feature = "json")]
use trogon_claims::{Dpop, DynamicClaims, IngestProfile, RawClaims};

fn issuer() -> Issuer {
    Issuer::try_new("issuer").unwrap()
}

fn text(name: WellKnownClaim, value: &'static str) -> Claim {
    Claim::builder(name.into(), ClaimValue::Text(ClaimText::from(value)))
        .issuer(issuer())
        .build()
}

fn identity(name: &'static str) -> Identity {
    let key = ClaimPropertyKey::try_new("info").unwrap();
    let values = vec![
        ClaimValue::Integer(i64::MIN),
        ClaimValue::Unsigned(Unsigned63::try_new(Unsigned63::MAX).unwrap()),
        ClaimValue::Timestamp(Timestamp::try_new(1234, 26, UtcOffset::try_from_minutes(-240).unwrap()).unwrap()),
        ClaimValue::Duration(std::time::Duration::new(13, 9)),
        ClaimValue::Map(BTreeMap::from([(key.clone(), ClaimValue::Double(-0.75))])),
        ClaimValue::Boolean(true),
        ClaimValue::Bytes(vec![11, 20]),
        ClaimValue::IpAddr(std::net::Ipv6Addr::LOCALHOST.into()),
    ];
    let extra = Claim::builder(WellKnownClaim::Groups.into(), ClaimValue::List(values))
        .issuer(Issuer::try_new("derived").unwrap())
        .original_issuer(issuer())
        .property(key, ClaimText::from("metadata"))
        .build();
    let actor = CurrentActor::try_new(
        ActorKey::Subject {
            issuer: ActorIssuer::AssumedFromToken(issuer()),
            sub: SubjectId::try_new("delegate").unwrap(),
        },
        vec![text(WellKnownClaim::Name, "current")],
        Some(
            PriorActor::try_new(
                ActorKey::Client {
                    issuer: ActorIssuer::Unstated,
                    client_id: ClientId::try_new("application").unwrap(),
                },
                vec![text(WellKnownClaim::Name, "prior")],
                None,
            )
            .unwrap(),
        ),
    )
    .unwrap();
    IdentityBuilder::new(
        AuthenticationType::try_new("manual").unwrap(),
        NameClaimType::new(WellKnownClaim::PreferredUsername.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    )
    .with_default_issuer(issuer())
    .push(text(WellKnownClaim::Sub, name))
    .push(text(WellKnownClaim::PreferredUsername, name))
    .push(text(WellKnownClaim::Roles, "member"))
    .push(extra)
    .actor(actor)
    .may_act(
        AuthorizedActor::try_new(
            ActorIssuer::Stated(issuer()),
            Some(SubjectId::try_new("eligible").unwrap()),
            None,
            vec![],
        )
        .unwrap(),
    )
    .context(AuthenticationContext::new(
        Some(ClaimText::from("strong")),
        vec![AuthenticationMethod::Mfa, AuthenticationMethod::from_value("custom")],
        Some(NumericDate::try_new(24, 789).unwrap()),
    ))
    .try_build()
    .unwrap()
    .try_with_kind(PrincipalKind::try_new("omit-classification").unwrap())
    .unwrap()
}

// Frozen output from the version 1 writer at 35a3f33. Keep this input independent of the current writer.
fn principal_v1() -> &'static str {
    include_str!("fixtures/principal-v1.json")
}

#[test]
fn reads_version_one_principal_with_original_provenance_and_assertions() {
    let principal = serde_json::from_str::<StoredPrincipal>(principal_v1())
        .unwrap()
        .into_trusted_principal();
    let [Identity::Authenticated(first), Identity::Anonymous, Identity::Authenticated(last)] = principal.identities()
    else {
        panic!("expected the original identity order");
    };
    assert_eq!(first.key().issuer().as_str(), "directory");
    assert_eq!(first.key().sub().as_str(), "first");
    let primary = principal.primary().as_authenticated().unwrap();
    assert_eq!(primary.key(), last.key());
    assert_eq!(primary.key().issuer().as_str(), "example");
    assert_eq!(primary.key().sub().as_str(), "primary");
    assert_eq!(principal.name(), Some("Ada"));
    assert_eq!(primary.kind(), None);

    let roles = WellKnownClaim::Roles.into();
    let mut assertions = principal.find_all(&roles);
    let reader = assertions.next().unwrap();
    assert_eq!(reader.identity().key(), first.key());
    assert_eq!(reader.claim().value(), &ClaimValue::Text(ClaimText::from("reader")));
    assert_eq!(reader.claim().issuer().as_str(), "directory");
    assert_eq!(reader.claim().original_issuer().as_str(), "registry");
    assert_eq!(
        reader.claim().properties()[&ClaimPropertyKey::try_new("source").unwrap()].as_str(),
        "staff"
    );
    let writer = assertions.next().unwrap();
    assert_eq!(writer.identity().key(), primary.key());
    assert_eq!(writer.claim().issuer().as_str(), "example");
    assert_eq!(writer.claim().value(), &ClaimValue::Text(ClaimText::from("writer")));
    assert!(assertions.next().is_none());

    let standard = primary.claims().standard();
    assert_eq!(
        standard.roles().unwrap().unwrap(),
        [RoleName::try_new("writer").unwrap()]
    );
    assert_eq!(standard.groups().unwrap(), Some(vec![]));
    let current = primary.actor().unwrap();
    assert_eq!(current.key().subject().unwrap().as_str(), "current");
    assert_eq!(
        current.key().issuer(),
        &ActorIssuer::Stated(Issuer::try_new("proxy").unwrap())
    );
    let mut prior = current.prior_actors();
    let client = prior.next().unwrap();
    assert_eq!(client.key().client_id().unwrap().as_str(), "prior");
    assert_eq!(client.key().issuer(), &ActorIssuer::Unstated);
    assert!(prior.next().is_none());
    let Binding::Asserted(confirmation) = primary.binding() else {
        panic!("a stored binding must require fresh proof");
    };
    assert_eq!(confirmation.jkt().unwrap().as_str(), "example-thumbprint");
}

#[test]
fn unsupported_versions_are_rejected_for_both_session_envelopes() {
    let mut principal: serde_json::Value = serde_json::from_str(principal_v1()).unwrap();
    let mut identity = json!({"version": principal["version"], "identity": principal["identities"][2]});
    assert!(from_value::<StoredIdentity>(identity.clone()).is_ok());
    identity["version"] = json!(255);
    principal["version"] = json!(255);
    assert!(from_value::<StoredIdentity>(identity).is_err());
    assert!(from_value::<StoredPrincipal>(principal).is_err());
}

#[test]
fn inconsistent_version_one_records_are_rejected_before_restoration() {
    let record: serde_json::Value = serde_json::from_str(principal_v1()).unwrap();
    assert!(from_value::<StoredPrincipal>(record.clone()).is_ok());
    for (pointer, replacement) in [
        ("/primary", json!(1)),
        (
            "/identities/0/Authenticated/claims/1/properties",
            json!([["source", "staff"], ["source", "other"]]),
        ),
        ("/identities/2/Authenticated/actors/0/client_id", json!("also-a-client")),
        ("/identities/2/Authenticated/actors/1/client_id", json!(null)),
        ("/identities/2/Authenticated/binding/Asserted/jkt", json!(null)),
        ("/identities/2/Authenticated/issuer", json!("different-issuer")),
        ("/identities/2/Authenticated/source_shapes/4/0", json!("roles")),
        ("/identities/2/Authenticated/source_shapes/3/0", json!("different-name")),
        ("/identities/2/Authenticated/unprojected", json!(["act", "cnf", "sub"])),
    ] {
        let mut invalid = record.clone();
        *invalid.pointer_mut(pointer).unwrap() = replacement;
        assert!(from_value::<StoredPrincipal>(invalid).is_err(), "{pointer}");
    }
}

#[test]
fn session_preserves_source_identity_and_primary_but_requires_reclassification() {
    let principal = Principal::new(identity("first"))
        .with_identity(Identity::Anonymous)
        .with_identity(identity("next"))
        .try_with_primary(PrimaryIdentityIndex::new(2))
        .unwrap();
    let data = to_value(&principal).unwrap();
    assert_eq!(data["version"], 1);
    assert!(!data.to_string().contains("omit-classification"));
    let restored = from_value::<StoredPrincipal>(data).unwrap().into_trusted_principal();
    assert_eq!(restored.name(), Some("next"));
    assert_eq!(restored.identities().len(), 3);
    assert!(!restored.identities()[1].is_authenticated());
    assert!(restored.is_in_role(&RoleName::try_new("member").unwrap()));
    let actual = restored.primary().as_authenticated().unwrap();
    let expected = principal.primary().as_authenticated().unwrap();
    assert_eq!(actual.key(), expected.key());
    assert_eq!(actual.context(), expected.context());
    assert_eq!(actual.claims(), expected.claims());
    assert_eq!(actual.actor(), expected.actor());
    assert_eq!(actual.may_act(), expected.may_act());
    assert_eq!(actual.kind(), None);
    assert_eq!(restored.claims().next().unwrap().identity().name(), Some("first"));
    assert!(actual.find_first(&WellKnownClaim::Iss.into()).is_none());
    let anonymous: Principal = Principal::anonymous();
    let restored = from_value::<StoredPrincipal>(to_value(anonymous).unwrap())
        .unwrap()
        .into_trusted_principal();
    assert!(!restored.is_authenticated());
}

#[test]
fn invalid_session_records_fail_closed() {
    let data = to_value(Principal::new(identity("first"))).unwrap();
    for (pointer, replacement) in [
        ("/version", json!(2)),
        ("/primary", json!(1)),
        ("/identities", json!([])),
        ("/identities/0/Authenticated/authentication_type", json!("")),
        ("/identities/0/Authenticated/name_claim_type", json!("")),
        ("/identities/0/Authenticated/claims/0/issuer", json!("")),
        ("/identities/0/Authenticated/claims/0/value", json!({"Boolean":false})),
    ] {
        let mut invalid = data.clone();
        *invalid.pointer_mut(pointer).unwrap() = replacement;
        assert!(from_value::<StoredPrincipal>(invalid).is_err(), "{pointer}");
    }
    for pointer in [
        "",
        "/identities/0/Authenticated",
        "/identities/0/Authenticated/claims/0",
    ] {
        let mut invalid = data.clone();
        invalid.pointer_mut(pointer).unwrap()["unexpected"] = json!(true);
        assert!(from_value::<StoredPrincipal>(invalid).is_err(), "{pointer}");
    }
    let mut invalid = data;
    let actors = &mut invalid["identities"][0]["Authenticated"]["actors"];
    *actors = json!(vec![actors[0].clone(); trogon_claims::constants::MAX_ACTOR_DEPTH + 1]);
    assert!(from_value::<StoredPrincipal>(invalid).is_err());
}

#[test]
fn a_single_identity_uses_the_same_version_and_trust_boundary() {
    let mut data = to_value(identity("primary")).unwrap();
    let saved = from_value::<StoredIdentity>(data.clone())
        .unwrap()
        .into_trusted_identity();
    assert_eq!(saved.as_authenticated().unwrap().name(), Some("primary"));
    data.as_object_mut().unwrap().remove("version");
    assert!(from_value::<StoredIdentity>(data).is_err());
}

#[cfg(feature = "json")]
#[test]
fn session_keeps_json_shapes_and_binding_assertions_without_proof() {
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let raw = RawClaims::from_slice(
        br#"{"iss":"issuer","sub":"user","roles":["admin",null],"groups":[],"cnf":{"jkt":"test"}}"#,
    )
    .unwrap();
    let original = Identity::<DynamicClaims>::ingest(&raw, &profile)
        .unwrap()
        .into_identity();
    let evidence = original
        .as_authenticated()
        .unwrap()
        .verify_binding::<Dpop>("test")
        .unwrap();
    for value in [original.clone(), original.try_with_verified_binding(evidence).unwrap()] {
        let restored = from_value::<StoredIdentity>(to_value(&value).unwrap())
            .unwrap()
            .into_trusted_identity();
        let actual = restored.as_authenticated().unwrap();
        assert!(matches!(actual.binding(), Binding::Asserted(_)));
        assert_eq!(actual.claims(), value.as_authenticated().unwrap().claims());
        assert!(!actual.is_in_role(&RoleName::try_new("admin").unwrap()));
        assert!(actual.claims().standard().roles().is_err());
        assert!(actual.claims().standard().groups().unwrap().unwrap().is_empty());
    }
}

#[test]
fn stores_without_json_ingest_preserve_projected_shape_and_actor_limits() {
    let mut data = to_value(identity("subject")).unwrap();
    let assertions = &mut data["identity"]["Authenticated"];
    assertions["claims"].as_array_mut().unwrap().pop();
    assertions["source_shapes"] = json!([
        ["sub", "Scalar"],
        ["preferred_username", "Scalar"],
        ["roles", "Array"],
        ["groups", "Array"]
    ]);
    assertions["unprojected"] = json!(["roles"]);
    let actor = assertions["actors"][0].clone();
    assertions["actors"] = json!(vec![actor; trogon_claims::constants::MAX_ACTOR_DEPTH]);
    let restored = from_value::<StoredIdentity>(data.clone())
        .unwrap()
        .into_trusted_identity();
    let actual = restored.as_authenticated().unwrap();
    assert!(!actual.is_in_role(&RoleName::try_new("member").unwrap()));
    assert!(actual.claims().standard().roles().is_err());
    assert!(actual.claims().standard().groups().unwrap().unwrap().is_empty());
    assert_eq!(
        actual.actor().unwrap().prior_actors().count() + 1,
        trogon_claims::constants::MAX_ACTOR_DEPTH
    );
    assert_eq!(to_value(restored).unwrap(), data);
    data["identity"]["Authenticated"]["source_shapes"][0][1] = json!("Array");
    assert!(from_value::<StoredIdentity>(data).is_err());
}

#[cfg(feature = "json")]
#[test]
fn encrypted_confirmation_is_refused_and_a_public_assertion_is_revalidated() {
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let ingest = |input| {
        Identity::<DynamicClaims>::ingest(&RawClaims::from_slice(input).unwrap(), &profile)
            .unwrap()
            .into_identity()
    };
    let opaque = ingest(br#"{"iss":"issuer","sub":"user","cnf":{"jwe":"example"}}"#);
    assert!(to_value(&opaque).is_err());
    assert!(to_value(Principal::new(opaque)).is_err());

    let original = ingest(
        br#"{"iss":"issuer","sub":"user","cnf":{"jwk":{"kty":"EC","crv":"P-256","x":"x","y":"y"},"other":"metadata"}}"#,
    );
    let data = to_value(&original).unwrap();
    let restored = from_value::<StoredIdentity>(data.clone())
        .unwrap()
        .into_trusted_identity();
    assert_eq!(
        restored.as_authenticated().unwrap().binding(),
        original.as_authenticated().unwrap().binding()
    );
    for (pointer, replacement) in [
        ("/identity/Authenticated/binding/Asserted/jwk/kty", json!("oct")),
        ("/identity/Authenticated/binding/Asserted/jku", json!("other")),
        (
            "/identity/Authenticated/binding/Asserted/other",
            json!([["jkt", "unexpected"]]),
        ),
        (
            "/identity/Authenticated/binding/Asserted/jwk/members",
            json!([["x", "one"], ["x", "two"]]),
        ),
    ] {
        let mut invalid = data.clone();
        *invalid.pointer_mut(pointer).unwrap() = replacement;
        assert!(from_value::<StoredIdentity>(invalid).is_err(), "{pointer}");
    }
}
