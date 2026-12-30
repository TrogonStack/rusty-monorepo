use super::{AwsBackend, AwsProfile, AwsRegion, AwsSecretArn};
use secrecy::{ExposeSecret, SecretString};
use std::fs;
use std::path::PathBuf;

const ARN: &str = "arn:aws:secretsmanager:us-west-2:123456789012:secret:service/key-AbCd12";
const VERSION: &str = "0123456789abcdef0123456789abcdef";

async fn backend(body: &str) -> (tempfile::TempDir, AwsBackend) {
    let body = body.to_owned();
    tokio::task::spawn_blocking(move || {
        let dir = tempfile::tempdir().expect("stub directory");
        let bin = dir.path().join("aws");
        let shim = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/op-stub.sh");
        std::os::unix::fs::symlink(shim, &bin).expect("link stub");
        let script = format!(
            r#"set -eu
[ "$AWS_CLI_HISTORY_FILE" = /dev/null ]
[ "$AWS_IGNORE_CONFIGURED_ENDPOINT_URLS" = true ]
[ "$1 $2 $3 $4" = "--profile testing --region us-west-2" ]
shift 8
case "$1" in
  configure) [ "$2 $3" = "get cli_history" ] && exit 1;;
  --endpoint-url) [ "$2" = "https://secretsmanager.us-west-2.amazonaws.com" ];;
esac
[ "$3" = secretsmanager ]
[ "$5" = --secret-id ] && [ "$6" = "{ARN}" ]
{body}"#
        );
        fs::write(bin.with_extension("body"), script).expect("write script");
        let mut backend = AwsBackend::new(
            AwsProfile::parse("testing").expect("profile"),
            AwsRegion::parse("us-west-2").expect("region"),
        );
        backend.bin = bin;
        (dir, backend)
    })
    .await
    .expect("prepare AWS fixture")
}

async fn recorded_args(path: PathBuf) -> String {
    tokio::task::spawn_blocking(move || fs::read_to_string(path))
        .await
        .expect("read AWS arguments")
        .expect("argv")
}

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

#[tokio::test]
async fn exact_text_in_stdin_and_readback_requires_current_version() {
    let (dir, aws) = backend(&format!(
        r#"case "$4" in
describe-secret) printf '%s' '{{"ARN":"{ARN}","LastChangedDate":1,"VersionIdsToStages":{{}}}}';;
put-secret-value)
  [ "$7 $8" = "--secret-string file:///dev/stdin" ]
  [ "$(wc -c | tr -d ' ')" = 10 ]
  printf '%s' '{{"ARN":"{ARN}","VersionId":"{VERSION}","VersionStages":["AWSCURRENT"]}}';;
get-secret-value)
  [ "$7 $8 $9 ${{10}}" = "--version-id {VERSION} --version-stage AWSCURRENT" ]
  printf '%s' '{{"ARN":"{ARN}","VersionId":"{VERSION}","VersionStages":["AWSCURRENT"],"SecretString":"test-only\n"}}';;
*) exit 2;;
esac"#
    ))
    .await;
    let arn = AwsSecretArn::parse(ARN).expect("ARN");
    assert!(
        aws.get_latest(&arn).await.expect("empty container").is_none(),
        "no first version"
    );
    assert!(
        aws.add_version(&arn, &SecretString::from("test-only\r\n"))
            .await
            .is_err(),
        "reject silent newline conversion"
    );
    let text = SecretString::from("test-only\n");
    let version = aws.add_version(&arn, &text).await.expect("put").expect("version");
    let observed = aws.get_version(&arn, &version).await.expect("read").expect("current");
    assert!(observed.expose_secret() == text.expose_secret(), "preserve LF");
    let argv = recorded_args(dir.path().join("aws.argv")).await;
    assert!(!argv.contains("test-only"), "no value in argv");
}

#[tokio::test]
async fn errors_never_disclose_cli_output_or_authorize_initialization() {
    let arn = AwsSecretArn::parse(ARN).expect("ARN");
    for body in [
        "echo 'AccessDeniedException test-only' >&2; exit 1",
        "echo 'ResourceNotFoundException test-only' >&2; exit 1",
    ] {
        let (_dir, aws) = backend(body).await;
        let error = aws.get_latest(&arn).await.expect_err("read failed");
        assert!(error.allows_fallback(), "unavailable sources allow fallback");
        assert!(!format!("{error:?}{error}").contains("test-only"), "redact CLI output");
    }
    for body in [
        "echo 'test-only'".to_string(),
        format!(r#"echo '{{"ARN":"{ARN}","LastChangedDate":1,"VersionIdsToStages":{{"{VERSION}":["AWSPREVIOUS"]}}}}'"#),
        format!(r#"echo '{{"ARN":"{ARN}","LastChangedDate":1,"DeletedDate":2}}'"#),
        format!(r#"echo '{{"ARN":"{ARN}XYZ","LastChangedDate":1}}'"#),
    ] {
        let (_dir, aws) = backend(&body).await;
        let error = aws.get_latest(&arn).await.expect_err("fail closed");
        assert!(!format!("{error:?}{error}").contains("test-only"), "redact CLI output");
        assert!(!error.allows_fallback(), "invalid replies must stop selection");
    }
}

#[tokio::test]
async fn mismatch_and_history_stop_before_access() {
    let (dir, aws) = backend("exit 2").await;
    let other =
        AwsSecretArn::parse("arn:aws:secretsmanager:us-west-1:123456789012:secret:service/key-AbCd12").expect("region");
    assert!(aws.get_latest(&other).await.is_err(), "wrong region");
    let argv = dir.path().join("aws.argv");
    let body = aws.bin.with_extension("body");
    let log = argv.clone();
    tokio::task::spawn_blocking(move || {
        assert!(!log.exists(), "reject before invocation");
        fs::write(body, "echo enabled").expect("replace stub");
    })
    .await
    .expect("enable history in fixture");
    assert!(
        aws.get_latest(&AwsSecretArn::parse(ARN).expect("arn")).await.is_err(),
        "history enabled"
    );
    assert!(!recorded_args(argv).await.contains("secretsmanager"), "no data call");
}

#[tokio::test]
async fn superseded_version_stops_fallback() {
    let arn = AwsSecretArn::parse(ARN).expect("ARN");
    let (_dir, aws) = backend(&format!(
        r#"case "$4" in
describe-secret) printf '%s' '{{"ARN":"{ARN}","LastChangedDate":1,"VersionIdsToStages":{{"{VERSION}":["AWSCURRENT"]}}}}';;
get-secret-value) echo '(InvalidRequestException)' >&2; exit 1;;
*) exit 2;;
esac"#
    )).await;
    let error = aws.get_latest(&arn).await.expect_err("current stage changed");
    assert!(
        !error.allows_fallback(),
        "never switch sources after a version mismatch"
    );
}
