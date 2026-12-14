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
use connectrpc::interceptor::{run_chain, run_chain_streaming, StreamRequest, UnaryRequest};
#[cfg(feature = "connectrpc")]
use connectrpc::{CodecFormat, ConnectError, ErrorCode, Interceptor, RequestContext, RequestHead, Spec, StreamType};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
#[cfg(feature = "axum")]
use std::sync::Mutex;
#[cfg(feature = "axum")]
use tower::ServiceExt;
#[cfg(feature = "axum")]
use trogon_claims_middleware::axum::require_bearer;
#[cfg(feature = "connectrpc")]
use trogon_claims_middleware::connectrpc::{authenticated, refined};

use http::header::AUTHORIZATION;
#[cfg(any(feature = "axum", feature = "connectrpc"))]
use http::header::{CACHE_CONTROL, WWW_AUTHENTICATE};
use http::{HeaderMap, HeaderValue};
use trogon_claims::{
    AuthenticatedPrincipal, AuthenticationType, Claim, ClaimText, DynamicClaims, IdentityBuilder, Issuer,
    NameClaimType, Principal, RoleClaimType, WellKnownClaim,
};
#[cfg(any(feature = "axum", feature = "connectrpc"))]
use trogon_claims::{Classified, Refined};
#[cfg(feature = "axum")]
use trogon_claims_middleware::ConcealmentReason;
#[cfg(any(feature = "axum", feature = "connectrpc"))]
use trogon_claims_middleware::RejectionPolicy;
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

#[cfg(feature = "axum")]
#[tokio::test]
async fn concealed_routes_share_one_response_but_retain_local_reasons() {
    let reasons = Arc::new(Mutex::new(Vec::new()));
    let events = Arc::clone(&reasons);
    let auth = BearerAuth::new(TestVerifier::default());
    let hidden = auth
        .clone()
        .with_rejection_policy(RejectionPolicy::Conceal)
        .with_concealment_observer(move |reason| events.lock().expect("observer").push(reason));
    let app = Router::new()
        .route("/private", get(|| async { "allowed" }))
        .route(
            "/denied",
            get(|| async { (StatusCode::FORBIDDEN, [("x-detail", "denied")], "denied") }),
        )
        .route("/absent", get(|| async { (StatusCode::NOT_FOUND, "absent") }))
        .route(
            "/refused",
            get(|| async { (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, "Bearer")]) }),
        )
        .route(
            "/classified",
            get(|_: AuthenticatedPrincipal<DynamicClaims, Refined<Classified>>| async { "classified" }),
        )
        .route("/broken", get(|| async { StatusCode::INTERNAL_SERVER_ERROR }))
        .route_layer(from_fn_with_state(hidden, require_bearer::<TestVerifier>))
        .merge(
            Router::new()
                .route("/normal", get(|| async { "normal" }))
                .route_layer(from_fn_with_state(auth, require_bearer::<TestVerifier>)),
        );
    let mut baseline = None;
    for (path, value, status) in [
        ("/private", None, StatusCode::NOT_FOUND),
        ("/private", Some("Bearer unknown"), StatusCode::NOT_FOUND),
        ("/denied", Some("Bearer member"), StatusCode::NOT_FOUND),
        ("/absent", Some("Bearer member"), StatusCode::NOT_FOUND),
        ("/refused", Some("Bearer member"), StatusCode::NOT_FOUND),
        ("/classified", Some("Bearer member"), StatusCode::NOT_FOUND),
        ("/broken", Some("Bearer member"), StatusCode::INTERNAL_SERVER_ERROR),
        ("/private", Some("Bearer offline"), StatusCode::SERVICE_UNAVAILABLE),
        ("/private", Some("Bearer member"), StatusCode::OK),
        ("/normal", None, StatusCode::UNAUTHORIZED),
    ] {
        let mut request = Request::builder().uri(path).body(Body::empty()).expect("request");
        if let Some(value) = value {
            *request.headers_mut() = headers(value);
        }
        let response = app.clone().oneshot(request).await.expect("service");
        assert_eq!(response.status(), status, "{path}");
        if status == StatusCode::NOT_FOUND {
            assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
            assert!(!response.headers().contains_key(WWW_AUTHENTICATE), "no challenge");
            assert_eq!(
                response.headers(),
                baseline.get_or_insert_with(|| response.headers().clone())
            );
            assert!(
                to_bytes(response.into_body(), 64).await.expect("body").is_empty(),
                "no details"
            );
        }
    }
    assert_eq!(
        *reasons.lock().expect("observer"),
        [
            ConcealmentReason::Missing,
            ConcealmentReason::Invalid,
            ConcealmentReason::Forbidden,
            ConcealmentReason::NotFound,
            ConcealmentReason::Unauthenticated,
            ConcealmentReason::Forbidden,
        ]
    );
}

#[cfg(feature = "connectrpc")]
#[tokio::test]
async fn connect_conceals_only_the_selected_method_before_and_after_verification() {
    let method = Spec::server("/example.User/Private", StreamType::Unary);
    let auth = BearerAuth::new(TestVerifier::default()).with_method_rejection_policy(method, RejectionPolicy::Conceal);
    let mut ctx = RequestContext::default().with_path(method.procedure);
    let mut baseline = None;
    for (path, request, code) in [
        (method.procedure, HeaderMap::new(), ErrorCode::NotFound),
        (method.procedure, headers("Bearer unknown"), ErrorCode::NotFound),
        (method.procedure, headers("Bearer offline"), ErrorCode::Unavailable),
        (
            "/example.User/PrivateOther",
            HeaderMap::new(),
            ErrorCode::Unauthenticated,
        ),
    ] {
        let mut head = RequestHead::new(path, &request, ctx.extensions_mut());
        let error = auth.intercept_head(&mut head).await.expect_err("reject");
        assert_eq!(error.code, code, "{path}");
        if code == ErrorCode::NotFound {
            assert_eq!(error.response_headers()[CACHE_CONTROL], "no-store");
            assert!(!error.response_headers().contains_key(WWW_AUTHENTICATE), "no challenge");
            let public = (error.message.clone(), error.response_headers().clone());
            assert_eq!(&public, baseline.get_or_insert_with(|| public.clone()));
        }
    }
    let input = headers("Bearer member");
    auth.intercept_head(&mut RequestHead::new(method.procedure, &input, ctx.extensions_mut()))
        .await
        .expect("verified");
    assert_eq!(
        authenticated::<DynamicClaims>(&ctx)
            .expect("attached")
            .key()
            .sub()
            .as_str(),
        "reader"
    );
    let chain: Vec<Arc<dyn Interceptor>> = vec![Arc::new(auth)];
    let req = UnaryRequest::new(ctx.clone(), Default::default(), CodecFormat::Proto);
    let denial = run_chain(&chain, req, |req| async move {
        refined::<DynamicClaims, Refined<Classified>>(&req.ctx)?;
        Err(ConnectError::internal("unexpected classification"))
    })
    .await
    .expect_err("unclassified caller");
    assert_eq!(denial.code, ErrorCode::NotFound);
    assert_eq!(
        &(denial.message.clone(), denial.response_headers().clone()),
        baseline.as_ref().expect("head baseline")
    );
    for code in [
        ErrorCode::PermissionDenied,
        ErrorCode::NotFound,
        ErrorCode::Unauthenticated,
        ErrorCode::Internal,
    ] {
        let req = UnaryRequest::new(ctx.clone(), Default::default(), CodecFormat::Proto);
        let error = run_chain(&chain, req, move |_| async move {
            Err(ConnectError::new(code, "private detail").with_headers(headers("private")))
        })
        .await
        .expect_err("handler rejected");
        if code == ErrorCode::Internal {
            assert_eq!(error.code, code);
        } else {
            assert_eq!(error.code, ErrorCode::NotFound);
            assert_eq!(
                &(error.message.clone(), error.response_headers().clone()),
                baseline.as_ref().expect("head baseline")
            );
        }
    }
}

#[cfg(feature = "connectrpc")]
#[tokio::test]
async fn connect_stream_establishment_respects_service_defaults_and_method_overrides() {
    let visible = Spec::server("/example.User/Watch", StreamType::ServerStream);
    let auth = BearerAuth::new(TestVerifier::default())
        .with_rejection_policy(RejectionPolicy::Conceal)
        .with_method_rejection_policy(visible, RejectionPolicy::Challenge);
    let chain: Vec<Arc<dyn Interceptor>> = vec![Arc::new(auth)];
    for (path, code) in [
        ("/example.User/Secret", ErrorCode::NotFound),
        (visible.procedure, ErrorCode::PermissionDenied),
    ] {
        let req = StreamRequest::new(RequestContext::default().with_path(path));
        let result = run_chain_streaming(&chain, req, Box::pin(futures_util::stream::empty()), |_, _| async {
            Err(ConnectError::permission_denied("private detail"))
        })
        .await;
        let error = result.err().expect("stream establishment rejected");
        assert_eq!(error.code, code, "{path}");
    }
}
