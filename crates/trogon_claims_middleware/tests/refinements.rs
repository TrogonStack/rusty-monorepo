#![cfg(all(feature = "axum", feature = "connectrpc"))]

use std::sync::Arc;
use std::time::Duration;

use axum::extract::FromRequestParts;
use axum::response::IntoResponse;
use connectrpc::{ErrorCode, RequestContext};
use http::header::WWW_AUTHENTICATE;
use http::request::Parts;
use http::{Request, StatusCode};
use trogon_claims::axum::{ExtractRefinement, PresentedProof, StepUpRequirement};
use trogon_claims::{
    AuthenticatedPrincipal, AuthenticationType, ClaimText, Classified, Delegated, Direct, Dpop, DynamicClaims,
    Identity, IngestProfile, Kind, NameClaimType, NumericDate, Principal, PrincipalKind, RawClaims, Refined,
    RoleClaimType, SenderConstrained, WellKnownClaim,
};
use trogon_claims_middleware::connectrpc::{refined, step_up};

struct Person;

impl Kind for Person {
    const KIND: &'static PrincipalKind = &PrincipalKind::from_static_unchecked("person");
}

type BoundPerson = Refined<Person, Direct, SenderConstrained<Dpop>>;

fn requests(body: &[u8], kind: &PrincipalKind, proof: Option<&str>) -> (Parts, RequestContext) {
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").expect("scheme"),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let raw = RawClaims::from_slice(body).expect("claims");
    let identity = Identity::<DynamicClaims>::ingest(&raw, &profile)
        .expect("identity")
        .into_identity()
        .try_with_kind(kind.clone())
        .expect("classified");
    let mut request = Request::new(());
    request.extensions_mut().insert(Arc::new(Principal::new(identity)));
    if let Some(proof) = proof {
        request.extensions_mut().insert(PresentedProof::<Dpop>::new(proof));
    }
    let mut ctx = RequestContext::default();
    *ctx.extensions_mut() = request.extensions().clone();
    (request.into_parts().0, ctx)
}

#[tokio::test]
async fn both_transports_refine_the_same_caller_and_challenge_stale_authentication() {
    let claims = br#"{"iss":"issuer","sub":"person","cnf":{"jkt":"key-a"},"acr":"mfa","auth_time":1000}"#;
    let (mut parts, ctx) = requests(claims, Person::KIND, Some("key-a"));
    let http = AuthenticatedPrincipal::<DynamicClaims, BoundPerson>::from_request_parts(&mut parts, &())
        .await
        .expect("bound Axum caller");
    let rpc = refined::<DynamicClaims, BoundPerson>(&ctx).expect("bound RPC caller");
    assert_eq!(http.binding().thumbprint(), "key-a");
    assert_eq!(http.binding().verified(), rpc.binding().verified());
    let requirement = StepUpRequirement::try_new(vec![ClaimText::from("mfa")], Some(Duration::from_secs(300)))
        .expect("valid requirement");
    let fresh = NumericDate::try_new(1300, 0).expect("fresh");
    let stale = NumericDate::try_new(1300, 1).expect("stale");
    requirement.check(http.context(), fresh).expect("fresh HTTP");
    requirement.check(rpc.context(), fresh).expect("fresh RPC");
    let response = requirement
        .check(http.context(), stale)
        .expect_err("challenge HTTP")
        .into_response();
    let error = requirement
        .check(rpc.context(), stale)
        .map_err(step_up)
        .expect_err("challenge RPC");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(error.code, ErrorCode::Unauthenticated);
    assert_eq!(
        response.headers()[WWW_AUTHENTICATE],
        error.response_headers()[WWW_AUTHENTICATE]
    );
}

async fn denied<R: ExtractRefinement>((mut parts, ctx): (Parts, RequestContext), code: ErrorCode) {
    let response = AuthenticatedPrincipal::<DynamicClaims, R>::from_request_parts(&mut parts, &())
        .await
        .expect_err("Axum denial")
        .into_response();
    let error = refined::<DynamicClaims, R>(&ctx).expect_err("RPC denial");
    assert_eq!(error.code, code, "unexpected RPC refinement status");
    assert_eq!(
        response.status(),
        if code == ErrorCode::PermissionDenied {
            StatusCode::FORBIDDEN
        } else {
            StatusCode::UNAUTHORIZED
        },
        "unexpected HTTP refinement status"
    );
    assert_eq!(
        response.headers().get(WWW_AUTHENTICATE),
        error.response_headers().get(WWW_AUTHENTICATE),
        "refinement challenges must agree"
    );
}

#[tokio::test]
async fn wrong_kind_and_wrong_delegation_are_forbidden_on_both_transports() {
    let claims = br#"{"iss":"issuer","sub":"person","act":{"sub":"agent"}}"#;
    let service = PrincipalKind::try_new("service").expect("kind");
    denied::<Refined<Person>>(requests(claims, &service, None), ErrorCode::PermissionDenied).await;
    denied::<Refined<Classified, Direct>>(requests(claims, Person::KIND, None), ErrorCode::PermissionDenied).await;
    let (mut parts, ctx) = requests(claims, Person::KIND, None);
    type Agent = Refined<Person, Delegated>;
    let http = AuthenticatedPrincipal::<DynamicClaims, Agent>::from_request_parts(&mut parts, &())
        .await
        .expect("Axum delegated");
    let rpc = refined::<DynamicClaims, Agent>(&ctx).expect("RPC delegated");
    assert_eq!(http.current_actor().key(), rpc.current_actor().key());
    assert_eq!(rpc.kind(), Person::KIND);
}

#[tokio::test]
async fn missing_and_mismatched_proofs_keep_the_axum_challenge_on_rpc() {
    let claims = br#"{"iss":"issuer","sub":"person","cnf":{"jkt":"key-a"}}"#;
    for proof in [None, Some("key-b")] {
        denied::<BoundPerson>(requests(claims, Person::KIND, proof), ErrorCode::Unauthenticated).await;
    }
}
