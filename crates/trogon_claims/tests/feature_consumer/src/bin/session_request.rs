mod jwt;

use axum_core::extract::FromRequestParts;
use http::Request;
use trogon_claims::axum::{insert_presented_proof, insert_principal, PresentedProof, Unauthenticated};
use trogon_claims::session::StoredPrincipal;
use trogon_claims::{
    AuthenticatedPrincipal, AuthenticationType, Binding, BindingError, BindingMethod, ClaimValue, Classified, Direct,
    Dpop, DynamicClaims, Identity, IngestProfile, NameClaimType, PrimaryIdentityIndex, Principal, PrincipalKind,
    Refined, RefinementError, RoleClaimType, RoleName, SenderConstrained, WellKnownClaim,
};

type Caller = AuthenticatedPrincipal<DynamicClaims, Refined<Classified, Direct, SenderConstrained<Dpop>>>;

// Synthetic output of a proof verifier, supplied independently of the session.
const THUMBPRINT: &str = "reader-device";

fn identity(json: &str) -> Identity {
    let claims = jwt::handoff(json).unwrap();
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    Identity::ingest(&claims, &profile).unwrap().into_identity()
}

fn restored_principal() -> Principal {
    let secondary =
        identity(r#"{"iss":"directory","sub":"staff","aud":"reader-api","exp":4102444800,"roles":["auditor"]}"#);
    let primary = identity(
        r#"{"iss":"accounts","sub":"reader","aud":"reader-api","exp":4102444800,"roles":["member"],"cnf":{"jkt":"reader-device"}}"#,
    );
    let evidence = primary
        .as_authenticated()
        .unwrap()
        .verify_binding::<Dpop>(THUMBPRINT)
        .unwrap();
    let classified = primary
        .try_with_verified_binding(evidence)
        .unwrap()
        .try_with_kind(PrincipalKind::try_new("original").unwrap())
        .unwrap();
    let principal = Principal::new(secondary)
        .with_identity(classified)
        .try_with_primary(PrimaryIdentityIndex::new(1))
        .unwrap();

    // This test owns both ends of the trusted, in-memory store.
    let record = serde_json::to_vec(&principal).unwrap();
    let stored: StoredPrincipal = serde_json::from_slice(&record).unwrap();
    stored.into_trusted_principal()
}

async fn extract(principal: Principal, proof: Option<PresentedProof<Dpop>>) -> Result<Caller, Unauthenticated> {
    let mut request = Request::new(());
    insert_principal(&mut request, principal);
    if let Some(proof) = proof {
        insert_presented_proof(&mut request, proof);
    }
    let (mut parts, _) = request.into_parts();
    Caller::from_request_parts(&mut parts, &()).await
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let restored = restored_principal();
    let primary = restored.primary().as_authenticated().unwrap();
    assert_eq!(primary.key().issuer().as_str(), "accounts");
    assert_eq!(primary.key().sub().as_str(), "reader");
    assert_eq!(primary.kind(), None);
    assert!(matches!(primary.binding(), Binding::Asserted(_)));
    assert_eq!(
        extract(restored.clone(), Some(PresentedProof::new(THUMBPRINT)))
            .await
            .unwrap_err(),
        Unauthenticated::Forbidden(RefinementError::Unclassified)
    );

    let [secondary, selected] = restored.identities() else {
        panic!("expected both source identities");
    };
    let classified = selected
        .clone()
        .try_with_kind(PrincipalKind::try_new("person").unwrap())
        .unwrap();
    let principal = Principal::new(secondary.clone())
        .with_identity(classified)
        .try_with_primary(PrimaryIdentityIndex::new(1))
        .unwrap();
    assert_eq!(
        extract(principal.clone(), None).await.unwrap_err(),
        Unauthenticated::BindingRequired(BindingMethod::Dpop)
    );
    assert_eq!(
        extract(principal.clone(), Some(PresentedProof::new("other-device")))
            .await
            .unwrap_err(),
        Unauthenticated::BindingRejected {
            method: BindingMethod::Dpop,
            error: BindingError::Mismatch(BindingMethod::Dpop),
        }
    );

    let caller = extract(principal, Some(PresentedProof::new(THUMBPRINT))).await.unwrap();
    assert_eq!(caller.kind().as_str(), "person");
    assert_eq!(caller.binding().thumbprint(), THUMBPRINT);
    assert_eq!(caller.name(), Some("reader"));
    let auditor = RoleName::try_new("auditor").unwrap();
    assert!(caller.is_in_role(&auditor));
    assert!(!caller.primary().is_in_role(&auditor));
    assert!(caller.primary().is_in_role(&RoleName::try_new("member").unwrap()));

    let roles = WellKnownClaim::Roles.into();
    let sources: Vec<_> = caller
        .find_all(&roles)
        .map(|entry| {
            let key = entry.identity().key();
            assert_eq!(entry.claim().issuer(), key.issuer());
            let ClaimValue::Text(role) = entry.claim().value() else {
                panic!("expected a textual role");
            };
            (key.issuer().as_str(), key.sub().as_str(), role.as_str())
        })
        .collect();
    assert_eq!(
        sources,
        [("directory", "staff", "auditor"), ("accounts", "reader", "member")]
    );
}
