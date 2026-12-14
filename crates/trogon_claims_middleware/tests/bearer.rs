#[cfg(feature = "axum")]
use axum::body::{to_bytes, Body};
#[cfg(feature = "axum")]
use axum::http::{Request, StatusCode};
#[cfg(feature = "axum")]
use axum::middleware::from_fn_with_state;
#[cfg(feature = "axum")]
use axum::routing::get;
#[cfg(feature = "axum")]
use axum::Router;
#[cfg(feature = "connectrpc")]
use connectrpc::{ErrorCode, Interceptor, RequestContext, RequestHead};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
#[cfg(feature = "axum")]
use tower::ServiceExt;
#[cfg(feature = "axum")]
use trogon_claims_middleware::axum::require_bearer;
#[cfg(feature = "connectrpc")]
use trogon_claims_middleware::connectrpc::authenticated;

use http::header::AUTHORIZATION;
#[cfg(any(feature = "axum", feature = "connectrpc"))]
use http::header::WWW_AUTHENTICATE;
use http::{HeaderMap, HeaderValue};
use trogon_claims::{
    AuthenticatedPrincipal, AuthenticationType, Claim, ClaimText, DynamicClaims, IdentityBuilder, Issuer,
    NameClaimType, Principal, RoleClaimType, WellKnownClaim,
};
use trogon_claims_middleware::{AuthenticationError, BearerAuth, BearerToken, BearerVerifier, VerificationError};

#[derive(Default)]
struct TestVerifier(Arc<AtomicUsize>);

impl BearerVerifier for TestVerifier {
    type Claims = DynamicClaims;

    async fn verify(&self, token: BearerToken<'_>) -> Result<Principal, VerificationError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        tokio::task::yield_now().await;
        let subject = match token.expose_for_verification() {
            "member" => "reader",
            "anonymous" => return Ok(Principal::anonymous()),
            "offline" => return Err(VerificationError::Unavailable),
            _ => return Err(VerificationError::Invalid),
        };
        let identity = IdentityBuilder::new(
            AuthenticationType::try_new("test").expect("scheme"),
            NameClaimType::new(WellKnownClaim::Sub.into()),
            RoleClaimType::new(WellKnownClaim::Roles.into()),
        )
        .with_default_issuer(Issuer::try_new("issuer").expect("issuer"))
        .push(Claim::builder(WellKnownClaim::Sub.into(), ClaimText::from(subject).into()).build())
        .try_build()
        .expect("synthetic identity");
        Ok(Principal::new(identity))
    }
}

fn headers(value: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, HeaderValue::from_static(value));
    headers
}

#[tokio::test]
async fn only_the_verified_principal_can_proceed() {
    let calls = Arc::new(AtomicUsize::new(0));
    let auth = BearerAuth::new(TestVerifier(Arc::clone(&calls)));
    let principal = auth.authenticate(&headers("bEaReR  member")).await.expect("verified");
    let current = AuthenticatedPrincipal::try_new(principal).expect("authenticated");
    assert_eq!(current.key().sub().as_str(), "reader");
    let mut duplicate = headers("Bearer member");
    duplicate.append(AUTHORIZATION, HeaderValue::from_static("Bearer member"));
    for (request, expected) in [
        (HeaderMap::new(), AuthenticationError::Missing),
        (duplicate, AuthenticationError::Invalid),
        (headers("Bearer"), AuthenticationError::Invalid),
        (headers("Bearer "), AuthenticationError::Invalid),
        (headers("Basic member"), AuthenticationError::Invalid),
        (headers("Bearer member extra"), AuthenticationError::Invalid),
        (headers("Bearer member,member"), AuthenticationError::Invalid),
        (headers("Bearer ="), AuthenticationError::Invalid),
        (headers("Bearer a=b"), AuthenticationError::Invalid),
    ] {
        assert_eq!(auth.authenticate(&request).await.err(), Some(expected));
    }
    assert_eq!(
        calls.load(Ordering::Relaxed),
        1,
        "malformed headers must stop before verification"
    );
    for (request, expected) in [
        (headers("Bearer anonymous"), AuthenticationError::Invalid),
        (headers("Bearer unknown"), AuthenticationError::Invalid),
        (headers("Bearer offline"), AuthenticationError::Unavailable),
    ] {
        assert_eq!(auth.authenticate(&request).await.err(), Some(expected));
    }
}

#[cfg(feature = "axum")]
#[tokio::test]
async fn axum_attaches_the_identity_and_short_circuits_rejections() {
    let app = Router::new()
        .route(
            "/",
            get(|caller: AuthenticatedPrincipal| async move { caller.key().sub().as_str().to_owned() }),
        )
        .route_layer(from_fn_with_state(
            BearerAuth::new(TestVerifier::default()),
            require_bearer::<TestVerifier>,
        ));
    for (input, status, challenge) in [
        (None, StatusCode::UNAUTHORIZED, Some("Bearer")),
        (
            Some("Bearer unknown"),
            StatusCode::UNAUTHORIZED,
            Some("Bearer error=\"invalid_token\""),
        ),
        (Some("Bearer offline"), StatusCode::SERVICE_UNAVAILABLE, None),
        (Some("Bearer member"), StatusCode::OK, None),
    ] {
        let mut request = Request::new(Body::empty());
        if let Some(value) = input {
            *request.headers_mut() = headers(value);
        }
        let response = app.clone().oneshot(request).await.expect("service");
        assert_eq!(response.status(), status);
        assert_eq!(
            response.headers().get(WWW_AUTHENTICATE).map(HeaderValue::as_bytes),
            challenge.map(str::as_bytes)
        );
        let body = to_bytes(response.into_body(), 64).await.expect("small response");
        assert_eq!(body.as_ref(), if status.is_success() { &b"reader"[..] } else { &[] });
    }
}

#[cfg(feature = "connectrpc")]
#[tokio::test]
async fn connect_attaches_only_after_verification_and_uses_protocol_errors() {
    let auth = BearerAuth::new(TestVerifier::default());
    let mut ctx = RequestContext::default();
    assert_eq!(
        authenticated::<DynamicClaims>(&ctx)
            .expect_err("missing interceptor")
            .code,
        ErrorCode::Internal
    );
    for (request, code, challenge) in [
        (HeaderMap::new(), ErrorCode::Unauthenticated, Some("Bearer")),
        (
            headers("Bearer unknown"),
            ErrorCode::Unauthenticated,
            Some("Bearer error=\"invalid_token\""),
        ),
        (headers("Bearer offline"), ErrorCode::Unavailable, None),
    ] {
        let mut head = RequestHead::new("/example.User/Me", &request, ctx.extensions_mut());
        let error = auth.intercept_head(&mut head).await.expect_err("rejection");
        assert_eq!(error.code, code);
        assert_eq!(
            error
                .response_headers()
                .get(WWW_AUTHENTICATE)
                .map(HeaderValue::as_bytes),
            challenge.map(str::as_bytes)
        );
        assert!(
            ctx.extensions().get::<Arc<Principal>>().is_none(),
            "rejections must not attach an identity"
        );
    }
    ctx.extensions_mut()
        .insert(Arc::new(Principal::<DynamicClaims>::anonymous()));
    assert_eq!(
        authenticated::<DynamicClaims>(&ctx)
            .expect_err("anonymous context")
            .code,
        ErrorCode::Internal
    );
    let input = headers("Bearer member");
    let mut head = RequestHead::new("/example.User/Me", &input, ctx.extensions_mut());
    auth.intercept_head(&mut head).await.expect("verified");
    assert_eq!(
        authenticated::<DynamicClaims>(&ctx)
            .expect("attached")
            .key()
            .sub()
            .as_str(),
        "reader"
    );
}
