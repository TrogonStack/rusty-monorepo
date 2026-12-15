use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use http::header::{AUTHORIZATION, CONTENT_TYPE};
use http::HeaderMap;
use prost::Message;
use prost_types::value::Kind;
use spicedb_grpc_tonic::v1::check_permission_response::Permissionship;
use spicedb_grpc_tonic::v1::consistency::Requirement;
use spicedb_grpc_tonic::v1::{self, CheckPermissionRequest, CheckPermissionResponse};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tonic::Code;
use trogon_claims::{
    CheckContext, CheckOutcome, CheckRequest, ClaimValue, ParamDeclaration, ParamName, RelationName, SubjectReference,
};
use trogon_claims_spicedb::{Consistency, SpiceDb, SpiceDbConfig, SpiceDbError, ZedToken};

fn credential() -> String {
    std::process::id().to_string()
}

struct Fixture {
    endpoint: String,
    requests: mpsc::UnboundedReceiver<CheckPermissionRequest>,
    task: JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Fixture {
    async fn start(response: CheckPermissionResponse) -> Self {
        let (send, requests) = mpsc::unbounded_channel();
        let handler = move |headers: HeaderMap, body: Bytes| {
            let send = send.clone();
            let response = response.clone();
            async move {
                assert!(
                    headers
                        .get(AUTHORIZATION)
                        .is_some_and(|value| value == &format!("Bearer {}", credential())),
                    "expected the configured service credential"
                );
                assert!(headers.contains_key("grpc-timeout"), "request deadline");
                assert_eq!(body[0], 0, "uncompressed gRPC");
                let incoming = CheckPermissionRequest::decode(&body[5..]).expect("request frame");
                let permission = incoming.permission.clone();
                send.send(incoming).expect("record request");
                if permission == "delay" {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
                let mut frame = vec![0];
                frame.extend_from_slice(
                    &u32::try_from(response.encoded_len())
                        .expect("response length")
                        .to_be_bytes(),
                );
                response.encode(&mut frame).expect("response frame");
                Response::builder()
                    .header(CONTENT_TYPE, "application/grpc")
                    .header("grpc-status", if permission == "unavailable" { "14" } else { "0" })
                    .header("grpc-message", "private-diagnostics")
                    .body(Body::from(frame))
                    .expect("test response")
            }
        };
        let app = Router::new().route("/authzed.api.v1.PermissionsService/CheckPermission", post(handler));
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let endpoint = format!("http://{}", listener.local_addr().expect("address"));
        let task = tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
        Self {
            endpoint,
            requests,
            task,
        }
    }

    async fn client(&self) -> SpiceDb {
        SpiceDb::connect(SpiceDbConfig {
            endpoint: &self.endpoint,
            service_credential: &credential(),
            deadline: Duration::from_secs(3),
        })
        .await
        .expect("client")
    }
}

fn request(permission: &str, context: Option<CheckContext>) -> CheckRequest {
    let subject: SubjectReference = "user:reader".parse().expect("subject");
    CheckRequest::new(
        "document:report".parse().expect("resource"),
        RelationName::try_new(permission.to_owned()).expect("permission"),
        &subject,
        context,
    )
}

fn response(permissionship: Permissionship) -> CheckPermissionResponse {
    CheckPermissionResponse {
        checked_at: Some(v1::ZedToken {
            token: "revision".into(),
        }),
        permissionship: permissionship as i32,
        ..Default::default()
    }
}

#[tokio::test]
async fn checks_use_the_full_subject_context_consistency_and_deadline() {
    let mut fixture = Fixture::start(response(Permissionship::HasPermission)).await;
    let client = fixture.client().await;
    let name = ParamName::try_new("tenant").expect("parameter");
    let declaration = ParamDeclaration::new([name.clone()]);
    let mut context = CheckContext::builder(&declaration);
    context.insert(name, ClaimValue::Text("blue".into())).expect("value");
    let check = request("approve", Some(context.build()));
    let first = client.check(&check, Consistency::FullyConsistent).await.expect("check");
    assert_eq!(first.outcome(), &CheckOutcome::HasPermission, "authorized");
    assert_eq!(first.checked_at().as_str(), "revision", "returned revision");
    let wire = fixture.requests.try_recv().expect("recorded request");
    assert_eq!(
        wire.consistency.expect("consistency").requirement,
        Some(Requirement::FullyConsistent(true)),
        "fresh check"
    );
    let resource = wire.resource.expect("resource");
    assert_eq!(
        (resource.object_type.as_str(), resource.object_id.as_str()),
        ("document", "report"),
        "resource"
    );
    let subject = wire.subject.expect("subject");
    assert!(subject.optional_relation.is_empty(), "direct subject");
    let user = subject.object.expect("user");
    assert_eq!(
        (user.object_type.as_str(), user.object_id.as_str()),
        ("user", "reader"),
        "subject"
    );
    assert_eq!(wire.permission, "approve", "permission");
    assert_eq!(
        wire.context.expect("context").fields["tenant"].kind,
        Some(Kind::StringValue("blue".into())),
        "context"
    );
    let token = first.checked_at();
    let revision = v1::ZedToken {
        token: token.as_str().into(),
    };
    for (mode, expected) in [
        (
            Consistency::AtLeastAsFresh(token.clone()),
            Requirement::AtLeastAsFresh(revision.clone()),
        ),
        (
            Consistency::AtExactSnapshot(token.clone()),
            Requirement::AtExactSnapshot(revision),
        ),
        (Consistency::MinimizeLatency, Requirement::MinimizeLatency(true)),
    ] {
        let _decision = client
            .clone()
            .check(&request("approve", None), mode)
            .await
            .expect("check");
        let wire = fixture.requests.try_recv().expect("recorded request");
        assert_eq!(
            wire.consistency.expect("consistency").requirement,
            Some(expected),
            "consistency round trip"
        );
        assert!(wire.context.is_none(), "absent context remains absent");
    }
}

#[tokio::test]
async fn distinguishes_denial_from_conditional_permission() {
    let denied = Fixture::start(response(Permissionship::NoPermission)).await;
    let check = request("approve", None);
    let decision = denied
        .client()
        .await
        .check(&check, Consistency::FullyConsistent)
        .await
        .expect("denial");
    assert_eq!(decision.outcome(), &CheckOutcome::NoPermission, "explicit denial");
    let mut conditional = response(Permissionship::ConditionalPermission);
    conditional.partial_caveat_info = Some(v1::PartialCaveatInfo {
        missing_required_context: vec!["tenant".into()],
    });
    let fixture = Fixture::start(conditional).await;
    let decision = fixture
        .client()
        .await
        .check(&check, Consistency::FullyConsistent)
        .await
        .expect("conditional");
    assert_eq!(
        decision.outcome(),
        &CheckOutcome::Conditional {
            missing: vec![ParamName::try_new("tenant").expect("parameter")]
        },
        "missing fields preserved"
    );
}

#[tokio::test]
async fn rejects_invalid_responses_instead_of_returning_decisions() {
    let mut absent = response(Permissionship::HasPermission);
    absent.checked_at = None;
    let mut unknown = response(Permissionship::NoPermission);
    unknown.permissionship = 800;
    let mut contradictory = response(Permissionship::HasPermission);
    contradictory.partial_caveat_info = Some(v1::PartialCaveatInfo {
        missing_required_context: vec!["tenant".into()],
    });
    for invalid in [
        absent,
        unknown,
        contradictory,
        response(Permissionship::Unspecified),
        response(Permissionship::ConditionalPermission),
    ] {
        let fixture = Fixture::start(invalid).await;
        let decision = fixture
            .client()
            .await
            .check(&request("approve", None), Consistency::FullyConsistent)
            .await;
        assert!(
            matches!(
                decision,
                Err(SpiceDbError::InvalidToken | SpiceDbError::Outcome(_) | SpiceDbError::InvalidCaveat)
            ),
            "invalid protocol response"
        );
    }
}

#[tokio::test]
async fn never_sends_an_over_budget_context() {
    let mut fixture = Fixture::start(response(Permissionship::HasPermission)).await;
    let name = ParamName::try_new("tenant").expect("parameter");
    let declaration = ParamDeclaration::new([name.clone()]);
    let mut context = CheckContext::builder(&declaration).with_budget(1);
    context.insert(name, ClaimValue::Text("blue".into())).expect("value");
    let client = fixture.client().await;
    let result = client
        .check(&request("approve", Some(context.build())), Consistency::FullyConsistent)
        .await;
    assert!(matches!(result, Err(SpiceDbError::Context(_))), "invalid context");
    assert!(fixture.requests.try_recv().is_err(), "must fail locally");
}

#[tokio::test]
async fn remote_failure_and_deadline_are_distinct_from_denial() {
    let fixture = Fixture::start(response(Permissionship::NoPermission)).await;
    let client = fixture.client().await;
    let error = client
        .check(&request("unavailable", None), Consistency::FullyConsistent)
        .await
        .err()
        .expect("RPC error");
    assert!(matches!(error, SpiceDbError::Rpc(Code::Unavailable)), "remote status");
    assert!(
        !format!("{error:?} {error}").contains("private-diagnostics"),
        "omit server diagnostics"
    );
    let impatient = SpiceDb::connect(SpiceDbConfig {
        endpoint: &fixture.endpoint,
        service_credential: &credential(),
        deadline: Duration::from_millis(300),
    })
    .await
    .expect("client");
    let failure = tokio::time::timeout(
        Duration::from_secs(2),
        impatient.check(&request("delay", None), Consistency::FullyConsistent),
    )
    .await
    .expect("bounded wait");
    assert!(matches!(failure, Err(SpiceDbError::DeadlineExceeded)), "deadline");
}

#[tokio::test]
async fn rejects_unsafe_or_malformed_settings_before_connecting() {
    let config = SpiceDbConfig {
        endpoint: "http://127.0.0.1:1",
        service_credential: &credential(),
        deadline: Duration::from_secs(1),
    };
    for endpoint in [
        "http://example.invalid:50051",
        "http://localhost:50051",
        "http://user@127.0.0.1:1234",
        "https://example.invalid/path",
        "https://example.invalid?query=true",
        "ftp://127.0.0.1",
    ] {
        let result = SpiceDb::connect(SpiceDbConfig { endpoint, ..config }).await;
        assert!(matches!(result, Err(SpiceDbError::InvalidEndpoint)), "invalid endpoint");
    }
    for deadline in [Duration::ZERO, Duration::MAX] {
        let result = SpiceDb::connect(SpiceDbConfig { deadline, ..config }).await;
        assert!(matches!(result, Err(SpiceDbError::InvalidTimeout)), "invalid deadline");
    }
    for service_credential in ["", " ", "a b", "a\nb"] {
        let result = SpiceDb::connect(SpiceDbConfig {
            service_credential,
            ..config
        })
        .await;
        assert!(
            matches!(result, Err(SpiceDbError::InvalidCredential)),
            "invalid service credential"
        );
    }
    assert!(ZedToken::try_new(" ").is_err(), "blank revision");
}

#[tokio::test]
async fn configuration_errors_omit_service_credentials() {
    let marker = credential();
    let malformed = format!("{marker} ");
    let error = SpiceDb::connect(SpiceDbConfig {
        endpoint: "http://127.0.0.1:1",
        service_credential: &malformed,
        deadline: Duration::from_secs(1),
    })
    .await
    .err()
    .expect("reject whitespace in credentials");
    assert!(matches!(error, SpiceDbError::InvalidCredential));
    assert!(!format!("{error:?} {error}").contains(&marker));
}
