use super::{AwsBackend, AwsProfile, AwsReference, AwsRegion, AwsSecretArn};
use crate::config::{SecretRead, SecretVar};
use crate::secrets::fake::FakeBackend;
use crate::secrets::{
    mirror, vars, Backend, MirrorError, MirrorOutcome, SecretAddress, SecretKey, SecretMap, SecretPath, SecretsSection,
};
use aws_sdk_secretsmanager::config::{Credentials, Region};
use aws_sdk_secretsmanager::{Client, Config};
use secrecy::SecretString;
use serde_json::{json, Value};
use std::time::Duration;
use tiny_http::{Header, Response, Server};
use tokio::task::JoinHandle;

const ARN: &str = "arn:aws:secretsmanager:us-west-2:123456789012:secret:service/key-AbCd12";
const VERSION: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn strict_aws_addresses() {
    for bad in [
        "short-name",
        "arn:aws:secretsmanager:us-west-2:1234:secret:service/key-AbCd12",
        "arn:aws:secretsmanager:us-west-2:123456789012:secret:service/key",
        "arn:aws:secretsmanager:us-west-2:123456789012:secret:service/../key-AbCd12",
        "arn:aws:secretsmanager:us-west-2.example:123456789012:secret:service/key-AbCd12",
        "arn:aws:secretsmanager:us-west-2:123456789012:secret:other:service/key-AbCd12",
    ] {
        assert!(AwsSecretArn::parse(bad).is_err(), "invalid address {bad}");
    }
    assert!(AwsProfile::parse("--debug").is_err(), "profile may not inject flags");
}

const PAYLOAD: &str = "test-only\r\n";

fn description() -> Value {
    json!({"ARN":ARN, "LastChangedDate":1, "VersionIdsToStages":{(VERSION):["AWSCURRENT"]}})
}

fn empty() -> Value {
    json!({"ARN":ARN,"LastChangedDate":1,"VersionIdsToStages":{}})
}

fn version() -> Value {
    json!({"ARN":ARN,"VersionId":VERSION,"VersionStages":["AWSCURRENT"]})
}

fn stored(text: &str) -> Value {
    let mut response = version();
    response["SecretString"] = json!(text);
    response
}

fn serve(server: Server, replies: Vec<(&'static str, Value)>) {
    for (operation, reply) in replies {
        let mut request = server
            .recv_timeout(Duration::from_secs(5))
            .expect("receive request")
            .expect("SDK call");
        let target = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("X-Amz-Target"))
            .expect("AWS operation");
        assert_eq!(
            target.value.as_str(),
            format!("secretsmanager.{operation}"),
            "requested operation"
        );
        let input: Value = serde_json::from_reader(request.as_reader()).expect("request JSON");
        assert_eq!(input["SecretId"], ARN, "always address the exact secret");
        if operation == "PutSecretValue" {
            assert!(
                input["SecretString"] == PAYLOAD,
                "preserve carriage returns and final newlines"
            );
        }
        if operation == "GetSecretValue" {
            assert_eq!(input["VersionId"], VERSION, "read the exact version");
            assert_eq!(input["VersionStage"], "AWSCURRENT", "reject superseded writes");
        }
        let status: u16 = if reply.get("__type").is_some() { 400 } else { 200 };
        request
            .respond(
                Response::from_string(reply.to_string())
                    .with_status_code(status)
                    .with_header(
                        Header::from_bytes(&b"Content-Type"[..], &b"application/x-amz-json-1.1"[..])
                            .expect("content type"),
                    ),
            )
            .expect("reply");
    }
}

async fn backend(replies: Vec<(&'static str, Value)>) -> (AwsBackend, JoinHandle<()>) {
    let server = tokio::task::spawn_blocking(|| Server::http("127.0.0.1:0").expect("loopback"))
        .await
        .expect("bind fixture");
    let endpoint = format!("http://{}", server.server_addr().to_ip().expect("TCP"));
    let handle = tokio::task::spawn_blocking(move || serve(server, replies));
    let config = Config::builder()
        .behavior_version_latest()
        .region(Region::new("us-west-2"))
        .credentials_provider(Credentials::new("fixture", "fixture", None, None, "test"))
        .endpoint_url(endpoint)
        .build();
    let aws = AwsBackend::new(
        AwsProfile::parse("testing").expect("profile"),
        AwsRegion::parse("us-west-2").expect("region"),
    );
    (aws.with_client(Client::from_conf(config)), handle)
}

async fn source() -> FakeBackend {
    let fake = FakeBackend::new();
    let mut map = SecretMap::new();
    map.insert(SecretKey::parse("token").expect("key"), SecretString::from(PAYLOAD));
    fake.set(&SecretPath::parse("deploy").expect("path"), &map)
        .await
        .expect("seed source");
    fake
}

#[tokio::test]
async fn mirror_previews_writes_verifies_and_detects_newline_drift() {
    let section: SecretsSection = toml::from_str(&format!(
        r#"
        [backends.src]
        kind = "keychain"
        [backends.dst]
        kind = "aws_secrets_manager"
        profile = "testing"
        region = "us-west-2"
        [mirrors.token]
        source = {{ backend = "src", path = "deploy", key = "token" }}
        targets = [{{ backend = "dst", secret = "{ARN}" }}]
    "#
    ))
    .expect("config");
    let mirror = section.resolve_mirrors().expect("mirrors").remove(0);
    let source = source().await;
    let (aws, handle) = backend(vec![
        ("DescribeSecret", empty()),
        ("DescribeSecret", empty()),
        ("DescribeSecret", empty()),
        ("PutSecretValue", version()),
        ("GetSecretValue", stored(PAYLOAD)),
        ("DescribeSecret", description()),
        ("GetSecretValue", stored(PAYLOAD)),
        ("DescribeSecret", description()),
        ("GetSecretValue", stored("test-only\n")),
        ("DescribeSecret", description()),
        ("GetSecretValue", stored("test-only\n")),
        ("DescribeSecret", description()),
        ("PutSecretValue", version()),
        ("GetSecretValue", stored("test-only\n")),
    ])
    .await;
    let resolve = |name: &str| {
        Ok(if name == "src" {
            Backend::Fake(source.clone())
        } else {
            Backend::Aws(aws.clone())
        })
    };
    for (apply, expected) in [
        (false, MirrorOutcome::WouldCreate),
        (true, MirrorOutcome::Created),
        (true, MirrorOutcome::UpToDate),
        (false, MirrorOutcome::WouldUpdate),
    ] {
        let mut results = mirror::mirror(&resolve, &mirror, apply).await.expect("read source");
        assert_eq!(results.remove(0).expect("mirror"), expected, "mirror outcome");
    }
    let mut results = mirror::mirror(&resolve, &mirror, true).await.expect("read source");
    assert!(
        matches!(results.remove(0), Err(MirrorError::ReadbackMismatch)),
        "reject mismatched readback"
    );
    handle.await.expect("all wire assertions");
}

#[tokio::test]
async fn errors_are_redacted_and_never_authorize_initialization() {
    let arn = AwsSecretArn::parse(ARN).expect("ARN");
    for problem in ["AccessDeniedException", "ResourceNotFoundException"] {
        let (aws, handle) = backend(vec![(
            "DescribeSecret",
            json!({"__type":problem, "message":"test-only"}),
        )])
        .await;
        let error = aws.get_latest(&arn).await.expect_err("read refused");
        assert!(error.allows_fallback(), "unavailable source may use another address");
        assert!(!format!("{error:?}{error}").contains("test-only"), "redact diagnostic");
        handle.await.expect("all wire assertions");
    }
    for invalid in [
        json!({"ARN":"test-only","LastChangedDate":1}),
        json!({"ARN":ARN,"LastChangedDate":1,"DeletedDate":2}),
        json!({"ARN":ARN,"LastChangedDate":1,"VersionIdsToStages":{(VERSION):["AWSPREVIOUS"]}}),
        json!({"ARN":ARN,"LastChangedDate":1,"VersionIdsToStages":{(VERSION):["AWSCURRENT"],"another":["AWSCURRENT"]}}),
    ] {
        let (aws, handle) = backend(vec![("DescribeSecret", invalid)]).await;
        let error = aws.get_latest(&arn).await.expect_err("invalid description");
        assert!(!error.allows_fallback(), "invalid replies must stop selection");
        assert!(
            !format!("{error:?}{error}").contains("test-only"),
            "redact unexpected identifier"
        );
        handle.await.expect("all wire assertions");
    }
}

#[tokio::test]
async fn binary_and_superseded_versions_never_select_a_working_fallback() {
    let primary = SecretVar::new(
        "aws".into(),
        SecretAddress::AwsSecretsManager(Box::new(AwsReference::new(AwsSecretArn::parse(ARN).expect("ARN")))),
    );
    let fallback = SecretVar::new(
        "backup".into(),
        SecretAddress::Keychain(crate::secrets::KeychainReference::new(
            SecretPath::parse("deploy").expect("path"),
            SecretKey::parse("token").expect("key"),
        )),
    );
    let read = SecretRead::with_fallbacks(primary, vec![fallback]);
    let backup = source().await;
    let mut binary = version();
    binary["SecretBinary"] = json!("AQID");
    let mut superseded = stored("test-only");
    superseded["VersionStages"] = json!(["AWSPREVIOUS"]);
    let mut mismatch = stored("test-only");
    mismatch["VersionId"] = json!("0123456789abcdef0123456789abcdee");
    for invalid in [
        binary,
        superseded,
        mismatch,
        json!({"__type":"InvalidRequestException","message":"test-only"}),
    ] {
        let (aws, handle) = backend(vec![("DescribeSecret", description()), ("GetSecretValue", invalid)]).await;
        let result = vars::fetch_with(
            |name| {
                Ok(if name == "aws" {
                    Backend::Aws(aws.clone())
                } else {
                    Backend::Fake(backup.clone())
                })
            },
            std::slice::from_ref(&read),
        )
        .await;
        assert!(result.is_err(), "refuse untrustworthy version");
        assert_eq!(backup.get_count(), 0, "never consult fallback");
        handle.await.expect("all wire assertions");
    }
}
